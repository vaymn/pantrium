use pantrium_core::foods::own::{self, NewOwnFood};
use pantrium_core::foods::{ciqual, normalize_name, Unit};
use pantrium_core::recipes::import::{
    import_recipe, ImportIngredient, ImportRecipe, ImportStep, ImportStepDetail,
    ImportStepIngredient,
};
use pantrium_core::{recipes, users, Error};
use sqlx::PgPool;

fn known(name: &str, quantity: f64) -> ImportIngredient {
    ImportIngredient {
        name: name.into(),
        unit: Default::default(),
        quantity,
        food_id: None,
        piece_grams: None,
        own_food_id: None,
        kcal: None,
        protein: None,
        carbs: None,
        fat: None,
    }
}

fn new(name: &str, quantity: f64, m: [f64; 4]) -> ImportIngredient {
    ImportIngredient {
        kcal: Some(m[0]),
        protein: Some(m[1]),
        carbs: Some(m[2]),
        fat: Some(m[3]),
        ..known(name, quantity)
    }
}

fn dahl(ings: Vec<ImportIngredient>, dry_run: bool) -> ImportRecipe {
    ImportRecipe {
        name: "Dahl".into(),
        portions: 4.0,
        default_slot: None,
        description: "Source : carnet".into(),
        ingredients: ings,
        steps: vec![
            ImportStep::Text("Rincer les lentilles".into()),
            ImportStep::Detailed(ImportStepDetail {
                text: "Cuire avec l'oignon".into(),
                ingredients: vec![
                    ImportStepIngredient {
                        name: "OIGNON".into(),
                        quantity: None,
                    },
                    ImportStepIngredient {
                        name: "lentilles corail".into(),
                        quantity: Some(100.0),
                    },
                ],
            }),
        ],
        dry_run,
    }
}

#[test]
fn names_are_normalized() {
    assert_eq!(normalize_name("  Œufs   Frais "), "oeufs frais");
    assert_eq!(normalize_name("Crème fraîche"), "creme fraiche");
    assert_eq!(normalize_name("Piment d'Espelette"), "piment d'espelette");
    // Web text: typographic apostrophe, decomposed accents, dashes, ø/ß.
    assert_eq!(normalize_name("Piment d’Espelette"), "piment d'espelette");
    assert_eq!(
        normalize_name("Cre\u{0300}me frai\u{0302}che"),
        "creme fraiche"
    );
    assert_eq!(normalize_name("Mi–cuit"), "mi-cuit");
    assert_eq!(
        normalize_name("Smørrebrød Weißwurst"),
        "smorrebrod weisswurst"
    );
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn import_copies_sources_and_estimates(pool: PgPool) {
    ciqual::load(
        &pool,
        "# source: Test\n3\tŒuf, cru\toeufs\t140\t12,5\t0,5\t10\n",
    )
    .await
    .unwrap();
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let other = users::ensure_user(&pool, "autre").await.unwrap();
    let lentils = own::create(
        &pool,
        u,
        NewOwnFood {
            name: "Lentilles corail bio".into(),
            kcal: 340.0,
            protein: 24.0,
            carbs: 50.0,
            fat: 1.5,
            unit: Default::default(),
        },
    )
    .await
    .unwrap();
    let theirs = own::create(
        &pool,
        other,
        NewOwnFood {
            name: "Oignon".into(),
            kcal: 1.0,
            protein: 0.0,
            carbs: 0.0,
            fat: 0.0,
            unit: Default::default(),
        },
    )
    .await
    .unwrap();

    let ings = || {
        vec![
            ImportIngredient {
                own_food_id: Some(lentils.id),
                ..known("Lentilles corail", 300.0)
            },
            new("Oignon", 220.0, [40.0, 1.1, 9.0, 0.1]),
        ]
    };
    // Dry run: full result, nothing saved.
    let dry = import_recipe(&pool, u, dahl(ings(), true)).await.unwrap();
    assert!(dry.dry_run);
    assert_eq!(dry.recipe.total.kcal, 1108.0);
    assert_eq!(dry.estimated, ["Oignon"]);
    assert!(recipes::list(&pool, u).await.unwrap().is_empty());

    let r = import_recipe(&pool, u, dahl(ings(), false)).await.unwrap();
    assert!(!r.dry_run);
    let saved = recipes::get(&pool, u, r.recipe.id).await.unwrap();
    assert_eq!(saved.total.kcal, 1108.0);
    assert_eq!(saved.description, "Source : carnet");
    // Lines keep the names of the import; the own food is the origin.
    assert_eq!(saved.items[0].name, "Lentilles corail");
    assert_eq!(
        saved.items[0].own_food.as_ref().map(|f| f.id),
        Some(lentils.id)
    );
    assert_eq!(
        saved.steps[1]
            .items
            .iter()
            .map(|i| (i.name.as_str(), i.quantity))
            .collect::<Vec<_>>(),
        [("Oignon", None), ("Lentilles corail", Some(100.0))]
    );
    // Importing creates no own food.
    assert_eq!(own::list(&pool, u).await.unwrap().len(), 1);

    // A reference food by piece; someone else's own food is refused.
    let mut omelette = dahl(
        vec![ImportIngredient {
            unit: Unit::Piece,
            food_id: Some(3),
            piece_grams: Some(50.0),
            ..known("Œufs", 3.0)
        }],
        false,
    );
    omelette.steps.clear();
    let o = import_recipe(&pool, u, omelette.clone()).await.unwrap();
    assert!(o.estimated.is_empty());
    assert_eq!(
        (o.recipe.items[0].unit, o.recipe.total.kcal),
        (Unit::Piece, 210.0)
    );
    omelette.ingredients[0] = ImportIngredient {
        own_food_id: Some(theirs.id),
        ..known("Oignon", 100.0)
    };
    match import_recipe(&pool, u, omelette).await {
        Err(Error::Validation(m)) => assert!(m.contains("unknown own food"), "{m}"),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn a_failing_import_creates_nothing(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let cases = [
        // No source and no values, after a valid line.
        (
            vec![
                new("Oignon", 220.0, [40.0, 1.1, 9.0, 0.1]),
                known("Lentilles corail", 300.0),
            ],
            "\"Lentilles corail\": give a food_id",
        ),
        // Impossible macros.
        (
            vec![
                new("Oignon", 220.0, [40.0, 1.1, 9.0, 0.1]),
                new("Lentilles corail", 300.0, [340.0, 120.0, 0.0, 0.0]),
            ],
            "item 2: protein",
        ),
        // Bad quantity.
        (
            vec![
                new("Oignon", 0.0, [40.0, 1.1, 9.0, 0.1]),
                new("Lentilles corail", 300.0, [340.0, 24.0, 50.0, 1.5]),
            ],
            "quantity",
        ),
        // The same ingredient twice (case and accents aside).
        (
            vec![
                new("Oignon", 100.0, [40.0, 1.1, 9.0, 0.1]),
                new("oignon", 50.0, [40.0, 1.1, 9.0, 0.1]),
            ],
            "is already listed",
        ),
        // A step names an ingredient that is not in the import.
        (
            vec![new("Oignon", 220.0, [40.0, 1.1, 9.0, 0.1])],
            "is not in the ingredients",
        ),
    ];
    for (ings, why) in cases {
        match import_recipe(&pool, u, dahl(ings, false)).await {
            Err(Error::Validation(m)) => assert!(m.contains(why), "{m} should say {why}"),
            other => panic!("expected a validation error ({why}), got {other:?}"),
        }
        assert!(recipes::list(&pool, u).await.unwrap().is_empty(), "{why}");
    }
}
