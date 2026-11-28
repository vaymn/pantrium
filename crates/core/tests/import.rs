use pantrium_core::import::{
    import_recipe, ImportIngredient, ImportRecipe, ImportStep, ImportStepDetail,
    ImportStepIngredient,
};
use pantrium_core::ingredients::{self, normalize_name, NewIngredient};
use pantrium_core::{recipes, users, Error};
use sqlx::PgPool;

fn known(name: &str, grams: f64) -> ImportIngredient {
    ImportIngredient {
        name: name.into(),
        grams,
        kcal: None,
        protein: None,
        carbs: None,
        fat: None,
        piece_g: None,
    }
}

fn new(name: &str, grams: f64, m: [f64; 4]) -> ImportIngredient {
    ImportIngredient {
        kcal: Some(m[0]),
        protein: Some(m[1]),
        carbs: Some(m[2]),
        fat: Some(m[3]),
        ..known(name, grams)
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
                        grams: None,
                    },
                    ImportStepIngredient {
                        name: "lentilles corail".into(),
                        grams: Some(100.0),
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
async fn import_reuses_creates_and_links(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let other = users::ensure_user(&pool, "autre").await.unwrap();
    let lentils = ingredients::create(
        &pool,
        u,
        NewIngredient {
            name: "Lentilles corail".into(),
            kcal: 340.0,
            protein: 24.0,
            carbs: 50.0,
            fat: 1.5,
            piece_g: None,
        },
    )
    .await
    .unwrap();
    // Another user's ingredient of the same name is not reused.
    ingredients::create(
        &pool,
        other,
        NewIngredient {
            name: "Oignon".into(),
            kcal: 1.0,
            protein: 0.0,
            carbs: 0.0,
            fat: 0.0,
            piece_g: None,
        },
    )
    .await
    .unwrap();

    let ings = || {
        vec![
            known("lentilles CORAIL", 300.0),
            new("Oignon", 220.0, [40.0, 1.1, 9.0, 0.1]),
        ]
    };
    // Dry run: full result, nothing saved.
    let dry = import_recipe(&pool, u, dahl(ings(), true)).await.unwrap();
    assert!(dry.dry_run);
    assert_eq!(dry.recipe.total.kcal, 1108.0);
    assert_eq!(dry.created.len(), 1);
    assert!(recipes::list(&pool, u).await.unwrap().is_empty());
    assert_eq!(ingredients::list(&pool, u).await.unwrap().len(), 1);

    let r = import_recipe(&pool, u, dahl(ings(), false)).await.unwrap();
    assert!(!r.dry_run);
    assert_eq!(
        (
            r.reused.len(),
            r.reused[0].ingredient.id,
            r.reused[0].given.as_str()
        ),
        (1, lentils.id, "lentilles CORAIL")
    );
    assert_eq!(
        r.created
            .iter()
            .map(|i| i.name.as_str())
            .collect::<Vec<_>>(),
        ["Oignon"]
    );
    let saved = recipes::get(&pool, u, r.recipe.id).await.unwrap();
    assert_eq!(saved.total.kcal, 1108.0);
    assert_eq!(saved.description, "Source : carnet");
    assert_eq!(saved.steps.len(), 2);
    assert_eq!(
        saved.steps[1]
            .items
            .iter()
            .map(|i| (i.ingredient.as_str(), i.grams))
            .collect::<Vec<_>>(),
        [("Oignon", None), ("Lentilles corail", Some(100.0))]
    );

    // "oeuf" finds an existing "Œuf".
    let oeuf = ingredients::create(
        &pool,
        u,
        NewIngredient {
            name: "Œuf".into(),
            kcal: 145.0,
            protein: 12.5,
            carbs: 0.7,
            fat: 10.0,
            piece_g: Some(60.0),
        },
    )
    .await
    .unwrap();
    let mut omelette = dahl(vec![known("oeuf", 120.0)], true);
    omelette.steps.clear();
    let o = import_recipe(&pool, u, omelette).await.unwrap();
    assert_eq!((o.created.len(), o.reused[0].ingredient.id), (0, oeuf.id));

    // A second import reuses both, including the one created just before.
    let again = import_recipe(&pool, u, dahl(ings(), false)).await.unwrap();
    assert!(again.created.is_empty());
    assert_eq!(again.reused.len(), 2);
    assert_eq!(ingredients::list(&pool, u).await.unwrap().len(), 3);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn a_failing_import_creates_nothing(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let cases = [
        // Missing macros for a new ingredient, after a valid new one.
        (
            vec![
                new("Oignon", 220.0, [40.0, 1.1, 9.0, 0.1]),
                known("Lentilles corail", 300.0),
            ],
            "Lentilles corail\" is a new ingredient",
        ),
        // Impossible macros.
        (
            vec![
                new("Oignon", 220.0, [40.0, 1.1, 9.0, 0.1]),
                new("Lentilles corail", 300.0, [340.0, 120.0, 0.0, 0.0]),
            ],
            "\"Lentilles corail\":",
        ),
        // Bad quantity: the recipe fails after the ingredients were inserted.
        (
            vec![
                new("Oignon", 0.0, [40.0, 1.1, 9.0, 0.1]),
                new("Lentilles corail", 300.0, [340.0, 24.0, 50.0, 1.5]),
            ],
            "grams",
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
        assert!(
            ingredients::list(&pool, u).await.unwrap().is_empty(),
            "{why}"
        );
        assert!(recipes::list(&pool, u).await.unwrap().is_empty(), "{why}");
    }
}
