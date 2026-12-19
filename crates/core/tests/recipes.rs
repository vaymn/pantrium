use pantrium_core::own_foods::{self, NewOwnFood, Unit};
use pantrium_core::recipes::{
    self, CookRecipe, ItemInput, NewRecipe, RecipePatch, Step, StepInput,
};
use pantrium_core::{dishes, foods, users, Error};
use sqlx::PgPool;
use uuid::Uuid;

/// Reference foods in the file format (values are made up).
const DATA: &str = "# source: Test Ciqual\n\
1\tRiz, cru\tcéréales\t350\t7\t77\t1\n\
3\tŒuf, cru\toeufs\t140\t12,5\t0,5\t10\n";

fn texts(steps: &[Step]) -> Vec<&str> {
    steps.iter().map(|s| s.text.as_str()).collect()
}

fn food(name: &str, kcal: f64, p: f64, c: f64, f: f64) -> NewOwnFood {
    NewOwnFood {
        name: name.into(),
        kcal,
        protein: p,
        carbs: c,
        fat: f,
        unit: Default::default(),
    }
}

/// A line with typed values per 100 g.
fn typed(name: &str, quantity: f64, v: [f64; 4]) -> ItemInput {
    ItemInput {
        name: Some(name.into()),
        quantity,
        kcal: Some(v[0]),
        protein: Some(v[1]),
        carbs: Some(v[2]),
        fat: Some(v[3]),
        ..Default::default()
    }
}

/// An existing line kept as is, with a new quantity.
fn keep(id: Uuid, quantity: f64) -> ItemInput {
    ItemInput {
        id: Some(id),
        quantity,
        ..Default::default()
    }
}

fn recipe(name: &str, items: Vec<ItemInput>) -> NewRecipe {
    NewRecipe {
        name: name.into(),
        description: String::new(),
        portions: 4.0,
        default_slot: None,
        steps: vec![],
        items,
    }
}

async fn chili(pool: &PgPool, u: Uuid) -> recipes::Recipe {
    let r = recipe(
        "Chili",
        vec![
            typed("Bœuf haché 5 %", 500.0, [125.0, 21.0, 0.0, 5.0]),
            typed("Riz cru", 300.0, [350.0, 7.0, 78.0, 1.0]),
        ],
    );
    recipes::create(pool, u, r).await.unwrap()
}

fn patch(v: serde_json::Value) -> RecipePatch {
    serde_json::from_value(v).unwrap()
}

async fn refused<T: std::fmt::Debug>(r: pantrium_core::Result<T>, why: &str) {
    match r {
        Err(Error::Validation(m)) => assert!(m.contains(why), "{m} should say {why}"),
        other => panic!("expected a validation error ({why}), got {other:?}"),
    }
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn own_food_rules(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let other = users::ensure_user(&pool, "autre").await.unwrap();
    own_foods::create(&pool, u, food("Skyr", 60.0, 10.0, 4.0, 0.2))
        .await
        .unwrap();
    // Names are unique per user, case-insensitively, but other users may reuse them.
    assert!(matches!(
        own_foods::create(&pool, u, food("skyr", 1.0, 0.0, 0.0, 0.0)).await,
        Err(Error::Conflict(_))
    ));
    own_foods::create(&pool, other, food("Skyr", 60.0, 10.0, 4.0, 0.2))
        .await
        .unwrap();
    // Impossible values per 100 g are refused; per piece, limits are wider.
    assert!(matches!(
        own_foods::create(&pool, u, food("Faux", 100.0, 120.0, 0.0, 0.0)).await,
        Err(Error::Validation(_))
    ));
    let roast = NewOwnFood {
        unit: Unit::Piece,
        ..food("Rôti", 1500.0, 120.0, 0.0, 90.0)
    };
    own_foods::create(&pool, u, roast).await.unwrap();
    assert!(matches!(
        own_foods::create(
            &pool,
            u,
            NewOwnFood {
                unit: Unit::Piece,
                ..food("Trop", 2001.0, 0.0, 0.0, 0.0)
            }
        )
        .await,
        Err(Error::Validation(_))
    ));
    assert_eq!(own_foods::list(&pool, other).await.unwrap().len(), 1);

    // Accents and ligatures do not make another name (#165), on create and on rename.
    own_foods::create(&pool, u, food("Œufs bio", 140.0, 12.5, 0.5, 10.0))
        .await
        .unwrap();
    for dup in ["oeufs bio", "OEUFS BIO ", "Œufs bio"] {
        assert!(matches!(
            own_foods::create(&pool, u, food(dup, 1.0, 0.0, 0.0, 0.0)).await,
            Err(Error::Conflict(_))
        ));
    }
    let creme = own_foods::create(&pool, u, food("Creme", 300.0, 2.0, 3.0, 30.0))
        .await
        .unwrap();
    let rename = |name: &str| own_foods::OwnFoodPatch {
        name: Some(name.into()),
        ..Default::default()
    };
    assert!(matches!(
        own_foods::update(&pool, u, creme.id, rename("oeufs bio")).await,
        Err(Error::Conflict(_))
    ));
    let creme = own_foods::update(&pool, u, creme.id, rename("Crème"))
        .await
        .unwrap();
    assert_eq!(creme.name, "Crème");
    // Concurrent creations of the same name: exactly one wins.
    let (a, b) = tokio::join!(
        own_foods::create(&pool, u, food("Pâtes fraîches", 280.0, 11.0, 52.0, 3.0)),
        own_foods::create(&pool, u, food("pates fraiches", 280.0, 11.0, 52.0, 3.0)),
    );
    assert!(a.is_ok() != b.is_ok());

    // Search: the user's own only, every word, those starting with the query first.
    let found = own_foods::search(&pool, u, "oeuf", 10).await.unwrap();
    assert_eq!(
        found.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
        ["Œufs bio"]
    );
    assert!(own_foods::search(&pool, other, "oeuf", 10)
        .await
        .unwrap()
        .is_empty());
    assert!(own_foods::search(&pool, u, "o", 10)
        .await
        .unwrap()
        .is_empty());

    // A value above the limits does not block other changes; the unit changes freely, with
    // values that fit the new one.
    sqlx::query("UPDATE own_foods SET kcal = 950 WHERE id = $1")
        .bind(creme.id)
        .execute(&pool)
        .await
        .unwrap();
    let renamed = own_foods::update(&pool, u, creme.id, rename("Crème épaisse"))
        .await
        .unwrap();
    assert_eq!(renamed.kcal, 950.0);
    let to_piece = serde_json::from_str(r#"{"unit": "piece", "kcal": 17}"#).unwrap();
    let c = own_foods::update(&pool, u, creme.id, to_piece)
        .await
        .unwrap();
    assert_eq!((c.unit, c.kcal), (Unit::Piece, 17.0));
    let back = serde_json::from_str(r#"{"unit": "g"}"#).unwrap();
    let roast = own_foods::list(&pool, u)
        .await
        .unwrap()
        .into_iter()
        .find(|i| i.name == "Rôti")
        .unwrap();
    assert!(matches!(
        own_foods::update(&pool, u, roast.id, back).await,
        Err(Error::Validation(_))
    ));
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn recipe_macros_are_computed(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let r = chili(&pool, u).await;
    // 500 g beef: 625 kcal, 105 P, 0 G, 25 L; 300 g rice: 1050 kcal, 21 P, 234 G, 3 L.
    assert_eq!(
        (r.total.kcal, r.total.protein, r.total.carbs, r.total.fat),
        (1675.0, 126.0, 234.0, 28.0)
    );
    assert_eq!(r.per_portion.kcal, 419.0);
    let beef = &r.items[0];
    assert_eq!(beef.name, "Bœuf haché 5 %");
    assert_eq!((beef.per_unit.kcal, beef.macros.kcal), (125.0, 625.0));
    assert!(beef.food.is_none() && beef.own_food.is_none() && !beef.edited);

    // items replaces the whole list; a kept line keeps its values.
    let r2 = recipes::update(
        &pool,
        u,
        r.id,
        RecipePatch {
            items: Some(vec![keep(beef.id, 100.0)]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        (r2.items.len(), r2.items[0].id, r2.total.kcal),
        (1, beef.id, 125.0)
    );

    // Quantities: whole numbers, ≤ 100 000 g, ≤ 1 000 pieces (#166).
    let egg = |q| ItemInput {
        unit: Some(Unit::Piece),
        ..typed("Œuf", q, [87.0, 7.5, 0.4, 6.0])
    };
    recipes::create(
        &pool,
        u,
        recipe(
            "Farine",
            vec![typed("Farine", 100_000.0, [350.0, 10.0, 72.0, 1.0])],
        ),
    )
    .await
    .unwrap();
    recipes::create(&pool, u, recipe("Œufs", vec![egg(1000.0)]))
        .await
        .unwrap();
    for (item, why) in [
        (
            typed("Farine", 100_001.0, [350.0, 10.0, 72.0, 1.0]),
            "cannot exceed",
        ),
        (egg(1001.0), "1000 pieces"),
        (egg(1.5), "whole number"),
        (typed("Riz", 12.5, [350.0, 7.0, 78.0, 1.0]), "whole number"),
        (typed("Riz", 0.0, [350.0, 7.0, 78.0, 1.0]), "must be > 0"),
        (
            typed("Faux", 100.0, [100.0, 120.0, 0.0, 0.0]),
            "cannot exceed 100",
        ),
        (
            ItemInput {
                fat: None,
                ..typed("Riz", 100.0, [350.0, 7.0, 78.0, 1.0])
            },
            "all four",
        ),
        (
            ItemInput {
                name: None,
                ..typed("Riz", 100.0, [350.0, 7.0, 78.0, 1.0])
            },
            "needs a name",
        ),
        (
            ItemInput {
                quantity: 100.0,
                ..Default::default()
            },
            "give food_id",
        ),
    ] {
        refused(
            recipes::create(&pool, u, recipe("Refusée", vec![item])).await,
            why,
        )
        .await;
    }
    // The failed recipes are not left behind.
    assert_eq!(recipes::list(&pool, u).await.unwrap().len(), 3);

    // Lines of another recipe, unknown or given twice are refused.
    let other_recipe = recipes::list(&pool, u)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.name == "Farine")
        .unwrap();
    for (items, why) in [
        (vec![keep(other_recipe.items[0].id, 10.0)], "unknown line"),
        (
            vec![keep(beef.id, 10.0), keep(beef.id, 20.0)],
            "given twice",
        ),
    ] {
        refused(
            recipes::update(
                &pool,
                u,
                r.id,
                RecipePatch {
                    items: Some(items),
                    ..Default::default()
                },
            )
            .await,
            why,
        )
        .await;
    }
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn lines_copy_their_source(pool: PgPool) {
    foods::load(&pool, DATA).await.unwrap();
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let other = users::ensure_user(&pool, "autre").await.unwrap();
    let skyr = own_foods::create(&pool, u, food("Skyr", 60.0, 10.0, 4.0, 0.2))
        .await
        .unwrap();
    let theirs = own_foods::create(&pool, other, food("Secret", 1.0, 0.0, 0.0, 0.0))
        .await
        .unwrap();
    let from_food = |id, q, piece: Option<f64>| ItemInput {
        food_id: Some(id),
        piece_grams: piece,
        quantity: q,
        ..Default::default()
    };
    let r = recipes::create(
        &pool,
        u,
        recipe(
            "Bol",
            vec![
                from_food(1, 200.0, None),
                // 2 eggs of 50 g: 70 kcal each.
                from_food(3, 2.0, Some(50.0)),
                ItemInput {
                    own_food_id: Some(skyr.id),
                    name: Some("Skyr nature".into()),
                    quantity: 150.0,
                    ..Default::default()
                },
            ],
        ),
    )
    .await
    .unwrap();
    let [rice, egg, sk] = &r.items[..] else {
        panic!()
    };
    assert_eq!(
        (rice.name.as_str(), rice.unit, rice.per_unit.kcal),
        ("Riz, cru", Unit::G, 350.0)
    );
    assert_eq!(rice.food.as_ref().map(|f| f.id), Some(1));
    assert_eq!(
        (egg.unit, egg.per_unit.kcal, egg.piece_grams),
        (Unit::Piece, 70.0, Some(50.0))
    );
    assert_eq!((sk.name.as_str(), sk.per_unit.kcal), ("Skyr nature", 60.0));
    assert_eq!(sk.own_food.as_ref().map(|f| f.name.as_str()), Some("Skyr"));
    // 700 + 140 + 90.
    assert_eq!(r.total.kcal, 930.0);
    assert!(r.items.iter().all(|i| !i.edited));

    // Refused sources: unknown, someone else's, both, a piece without its weight, a unit that
    // is not the own food's, piece_grams without a food.
    for (item, why) in [
        (from_food(99, 100.0, None), "unknown food 99"),
        (
            ItemInput {
                own_food_id: Some(theirs.id),
                quantity: 1.0,
                ..Default::default()
            },
            "unknown own food",
        ),
        (
            ItemInput {
                own_food_id: Some(skyr.id),
                ..from_food(1, 100.0, None)
            },
            "not both",
        ),
        (
            ItemInput {
                unit: Some(Unit::Piece),
                ..from_food(3, 2.0, None)
            },
            "give piece_grams",
        ),
        (
            ItemInput {
                own_food_id: Some(skyr.id),
                unit: Some(Unit::Piece),
                quantity: 1.0,
                ..Default::default()
            },
            "counted by weight",
        ),
        (
            ItemInput {
                piece_grams: Some(50.0),
                ..typed("Œuf", 1.0, [70.0, 6.0, 0.3, 5.0])
            },
            "only used with food_id",
        ),
    ] {
        refused(
            recipes::create(&pool, u, recipe("Refusée", vec![item])).await,
            why,
        )
        .await;
    }

    // Changing or deleting the sources changes nothing in the recipe.
    own_foods::update(
        &pool,
        u,
        skyr.id,
        serde_json::from_str(r#"{"kcal": 80}"#).unwrap(),
    )
    .await
    .unwrap();
    sqlx::query("UPDATE foods SET kcal = 360 WHERE id = 1")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        recipes::get(&pool, u, r.id).await.unwrap().total.kcal,
        930.0
    );

    // Values typed over a copied line mark it edited; sent back unchanged, the mark stays.
    let all = |r: &recipes::Recipe, rice: ItemInput| {
        vec![rice, keep(r.items[1].id, 2.0), keep(r.items[2].id, 150.0)]
    };
    let mut fix = typed("Riz, cru", 200.0, [340.0, 7.0, 77.0, 1.0]);
    fix.id = Some(rice.id);
    let r = recipes::update(
        &pool,
        u,
        r.id,
        RecipePatch {
            items: Some(all(&r, fix.clone())),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(r.items[0].edited);
    assert_eq!(
        r.items[0].food.as_ref().map(|f| f.id),
        Some(1),
        "the origin stays"
    );
    let r = recipes::update(
        &pool,
        u,
        r.id,
        RecipePatch {
            items: Some(all(&r, fix)),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(r.items[0].edited);
    // Typed values equal to the source's are not an edit.
    let mut same = typed("Riz, cru", 200.0, [360.0, 7.0, 77.0, 1.0]);
    same.id = Some(rice.id);
    let r = recipes::update(
        &pool,
        u,
        r.id,
        RecipePatch {
            items: Some(all(&r, same)),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(!r.items[0].edited);

    // Refresh copies the source's current values again.
    let r = recipes::refresh_item(&pool, u, r.id, r.items[2].id)
        .await
        .unwrap();
    assert_eq!(
        (r.items[2].per_unit.kcal, r.items[2].name.as_str()),
        (80.0, "Skyr nature")
    );
    sqlx::query("UPDATE foods SET kcal = 120 WHERE id = 3")
        .execute(&pool)
        .await
        .unwrap();
    let r = recipes::refresh_item(&pool, u, r.id, r.items[1].id)
        .await
        .unwrap();
    assert_eq!(r.items[1].per_unit.kcal, 60.0, "per piece of 50 g");
    // Giving the source again in an update copies it too.
    let again = ItemInput {
        id: Some(r.items[0].id),
        ..from_food(1, 200.0, None)
    };
    let r = recipes::update(
        &pool,
        u,
        r.id,
        RecipePatch {
            items: Some(all(&r, again)),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        (r.items[0].per_unit.kcal, r.items[0].edited),
        (360.0, false)
    );
    // Other users cannot refresh; a typed line has nothing to refresh from.
    assert!(matches!(
        recipes::refresh_item(&pool, other, r.id, r.items[0].id).await,
        Err(Error::NotFound)
    ));
    let c = chili(&pool, u).await;
    refused(
        recipes::refresh_item(&pool, u, c.id, c.items[0].id).await,
        "no origin",
    )
    .await;

    // An own food whose unit changed cannot be refreshed into a line counted otherwise.
    own_foods::update(
        &pool,
        u,
        skyr.id,
        serde_json::from_str(r#"{"unit": "piece", "kcal": 90}"#).unwrap(),
    )
    .await
    .unwrap();
    refused(
        recipes::refresh_item(&pool, u, r.id, r.items[2].id).await,
        "no longer counted",
    )
    .await;

    // Deleting the sources: the lines keep their values and lose the link.
    own_foods::delete(&pool, u, skyr.id).await.unwrap();
    sqlx::query("DELETE FROM foods WHERE id = 1")
        .execute(&pool)
        .await
        .unwrap();
    let r2 = recipes::get(&pool, u, r.id).await.unwrap();
    assert_eq!(r2.total.kcal, r.total.kcal);
    assert!(r2.items[2].own_food.is_none() && r2.items[0].food.is_none());
    refused(
        recipes::refresh_item(&pool, u, r.id, r.items[0].id).await,
        "no origin",
    )
    .await;
    // Values typed over an origin deleted meanwhile (a stale editor): saved, without the origin.
    let stale = ItemInput {
        id: Some(r.items[2].id),
        own_food_id: Some(skyr.id),
        ..typed("Skyr nature", 150.0, [70.0, 10.0, 4.0, 0.2])
    };
    let r4 = recipes::update(
        &pool,
        u,
        r.id,
        RecipePatch {
            items: Some(vec![
                keep(r.items[0].id, 200.0),
                keep(r.items[1].id, 2.0),
                stale,
            ]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        (
            r4.items[2].per_unit.kcal,
            r4.items[2].own_food.is_none(),
            r4.items[2].edited
        ),
        (70.0, true, false)
    );
    // A kept line whose origin is gone keeps its values.
    let r3 = recipes::update(
        &pool,
        u,
        r.id,
        RecipePatch {
            items: Some(vec![keep(r.items[0].id, 100.0)]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(r3.items[0].macros.kcal, 360.0);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn cooking_creates_a_batch_dish(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let r = chili(&pool, u).await;
    let d = recipes::cook(
        &pool,
        u,
        CookRecipe {
            recipe_id: r.id,
            scale: 2.0,
            portions: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        (d.kind, d.portions, d.portions_left, d.recipe_id),
        (dishes::DishKind::Batch, Some(8.0), Some(8.0), Some(r.id))
    );
    assert!(
        (d.kcal * 8.0 - 3350.0).abs() < 1e-9,
        "per portion = double totals / 8"
    );
    assert!(d.description.contains("1 kg Bœuf"), "{}", d.description);

    let d = recipes::cook(
        &pool,
        u,
        CookRecipe {
            recipe_id: r.id,
            scale: 1.0,
            portions: Some(5.0),
        },
    )
    .await
    .unwrap();
    assert!((d.kcal - 335.0).abs() < 1e-9);

    // Deleting the recipe keeps its dishes.
    recipes::delete(&pool, u, r.id).await.unwrap();
    assert_eq!(dishes::get(&pool, u, d.id).await.unwrap().recipe_id, None);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn default_portions_round_to_half(pool: PgPool) {
    assert_eq!(recipes::default_portions(3.0, 1.25), 4.0);
    assert_eq!(recipes::default_portions(3.0, 0.1), 0.5);
    assert_eq!(recipes::default_portions(2.5, 1.5), 4.0);
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let r = chili(&pool, u).await;
    // 4 × 1.3 = 5.2 → 5 portions, no error when the caller gives no portions.
    let d = recipes::cook(
        &pool,
        u,
        CookRecipe {
            recipe_id: r.id,
            scale: 1.3,
            portions: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(d.portions, Some(5.0));
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn deleting_a_user_cascades_through_recipes(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let skyr = own_foods::create(&pool, u, food("Skyr", 60.0, 10.0, 4.0, 0.2))
        .await
        .unwrap();
    let mut r = recipe(
        "Bol",
        vec![ItemInput {
            own_food_id: Some(skyr.id),
            quantity: 100.0,
            ..Default::default()
        }],
    );
    r.steps = vec![StepInput::Detailed(recipes::StepDetail {
        text: "Servir".into(),
        items: vec![recipes::StepItemInput {
            item: Some(0),
            item_id: None,
            quantity: None,
        }],
    })];
    recipes::create(&pool, u, r).await.unwrap();
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(u)
        .execute(&pool)
        .await
        .unwrap();
    for table in ["own_foods", "recipe_items", "recipe_step_items"] {
        let left: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM {table}"))
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0, "{table}");
    }
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn steps_are_ordered_replaced_and_validated(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let other = users::ensure_user(&pool, "autre").await.unwrap();
    let r = chili(&pool, u).await;
    assert!(r.steps.is_empty());
    let mut with_steps = NewRecipe {
        name: "Pâtes".into(),
        description: String::new(),
        portions: 1.0,
        default_slot: None,
        items: vec![],
        steps: vec!["  Bouillir ".into(), " ".into(), "Égoutter".into()],
    };
    assert_eq!(
        texts(
            &recipes::create(&pool, u, with_steps.clone())
                .await
                .unwrap()
                .steps
        ),
        ["Bouillir", "Égoutter"]
    );
    with_steps.steps = vec!["x".repeat(1001).into()];
    assert!(matches!(
        recipes::create(&pool, u, with_steps).await,
        Err(Error::Validation(_))
    ));

    let set = |steps: Vec<&str>| RecipePatch {
        steps: Some(steps.into_iter().map(StepInput::from).collect()),
        ..Default::default()
    };
    // Trimmed, empty steps dropped, order kept.
    let r = recipes::update(
        &pool,
        u,
        r.id,
        set(vec![" Dorer ", "", "Mijoter", "  ", "Servir"]),
    )
    .await
    .unwrap();
    assert_eq!(texts(&r.steps), ["Dorer", "Mijoter", "Servir"]);
    // A patch without steps keeps them; the list reads back the same way.
    let r = recipes::update(
        &pool,
        u,
        r.id,
        RecipePatch {
            description: Some("Se congèle bien".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(r.steps.len(), 3);
    let listed = recipes::list(&pool, u).await.unwrap();
    assert_eq!(listed.iter().find(|x| x.id == r.id).unwrap().steps, r.steps);
    // Replacement reorders.
    let r = recipes::update(&pool, u, r.id, set(vec!["Servir", "Dorer"]))
        .await
        .unwrap();
    assert_eq!(texts(&r.steps), ["Servir", "Dorer"]);

    // Limits; a refused update leaves the steps unchanged.
    let long = "x".repeat(1001);
    assert!(matches!(
        recipes::update(&pool, u, r.id, set(vec![&long])).await,
        Err(Error::Validation(_))
    ));
    let many = vec!["a"; 101];
    assert!(matches!(
        recipes::update(&pool, u, r.id, set(many)).await,
        Err(Error::Validation(_))
    ));
    assert_eq!(
        texts(&recipes::get(&pool, u, r.id).await.unwrap().steps),
        ["Servir", "Dorer"]
    );
    recipes::update(&pool, u, r.id, set(vec!["a"; 100]))
        .await
        .unwrap();

    // Other users see and change nothing.
    assert!(recipes::list(&pool, other).await.unwrap().is_empty());
    assert!(matches!(
        recipes::update(&pool, other, r.id, set(vec!["volé"])).await,
        Err(Error::NotFound)
    ));
    assert_eq!(recipes::get(&pool, u, r.id).await.unwrap().steps.len(), 100);
}

/// Migration 0005 splits multi-line descriptions into steps.
#[sqlx::test(migrations = false)]
async fn migration_splits_descriptions_into_steps(pool: PgPool) {
    use sqlx::migrate::Migrate;
    let mut conn = pool.acquire().await.unwrap();
    conn.ensure_migrations_table().await.unwrap();
    for m in pantrium_core::MIGRATOR.iter().filter(|m| m.version < 5) {
        conn.apply(m).await.unwrap();
    }
    drop(conn);
    // Schema before 0010: the login column is still `name`.
    let u: Uuid = sqlx::query_scalar("INSERT INTO users (name) VALUES ('moi') RETURNING id")
        .fetch_one(&pool)
        .await
        .unwrap();
    let mk = |name: &'static str, desc: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO recipes (user_id, name, description, portions) VALUES ($1, $2, $3, 1) RETURNING id",
            )
            .bind(u)
            .bind(name)
            .bind(desc)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let multi = mk(
        "Multi",
        "1. Couper\r\n\n  2) Cuire  \n- Servir\n2 oignons émincés\n",
    )
    .await;
    let many = mk("Longue", Box::leak("a\n".repeat(101).into_boxed_str())).await;
    let wide = mk(
        "Large",
        Box::leak(format!("a\n{}", "b".repeat(1001)).into_boxed_str()),
    )
    .await;
    let single = mk("Une", "Se congèle bien").await;
    let empty = mk("Vide", "").await;
    let mut conn = pool.acquire().await.unwrap();
    for m in pantrium_core::MIGRATOR.iter().filter(|m| m.version >= 5) {
        conn.apply(m).await.unwrap();
    }
    drop(conn);
    let r = recipes::get(&pool, u, multi).await.unwrap();
    assert_eq!(
        texts(&r.steps),
        ["Couper", "Cuire", "Servir", "2 oignons émincés"]
    );
    assert_eq!(r.description, "");
    let r = recipes::get(&pool, u, single).await.unwrap();
    assert!(r.steps.is_empty());
    assert_eq!(r.description, "Se congèle bien");
    // Descriptions that would break the step limits stay as remarks.
    for id in [many, wide] {
        let r = recipes::get(&pool, u, id).await.unwrap();
        assert!(r.steps.is_empty());
        assert!(!r.description.is_empty());
    }
    assert!(recipes::get(&pool, u, empty)
        .await
        .unwrap()
        .steps
        .is_empty());
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn duplicate_makes_an_independent_copy(pool: PgPool) {
    use pantrium_core::recipes::{DuplicateRecipe, StepDetail, StepItemInput};
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let other = users::ensure_user(&pool, "autre").await.unwrap();
    let r = chili(&pool, u).await;
    let r = recipes::update(
        &pool,
        u,
        r.id,
        RecipePatch {
            description: Some("Meilleur le lendemain".into()),
            default_slot: Some(Some(pantrium_core::model::Slot::Dinner)),
            steps: Some(vec![
                "Dorer".into(),
                StepInput::Detailed(StepDetail {
                    text: "Mijoter".into(),
                    items: vec![StepItemInput {
                        item: Some(1),
                        item_id: None,
                        quantity: Some(100.0),
                    }],
                }),
            ]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let dup = |name: Option<&str>| DuplicateRecipe {
        recipe_id: r.id,
        name: name.map(String::from),
    };

    let c = recipes::duplicate(&pool, u, dup(None)).await.unwrap();
    assert_ne!(c.id, r.id);
    assert_eq!(c.name, "Chili (copie)");
    assert_eq!(
        (&c.description, c.portions, c.default_slot, texts(&c.steps)),
        (&r.description, r.portions, r.default_slot, texts(&r.steps))
    );
    let lines = |r: &recipes::Recipe| {
        r.items
            .iter()
            .map(|i| (i.name.clone(), i.quantity, i.per_unit))
            .collect::<Vec<_>>()
    };
    assert_eq!(lines(&c), lines(&r));
    // The copy has its own lines, and its steps point at them.
    assert!(c.items.iter().all(|i| r.items.iter().all(|o| o.id != i.id)));
    assert_eq!(c.steps[1].items[0].item_id, c.items[1].id);
    assert_eq!(c.steps[1].items[0].quantity, Some(100.0));
    assert_eq!(c.total.kcal, r.total.kcal);
    assert_eq!(
        recipes::duplicate(&pool, u, dup(None)).await.unwrap().name,
        "Chili (copie 2)"
    );
    assert_eq!(
        recipes::duplicate(&pool, u, dup(Some(" Chili végé ")))
            .await
            .unwrap()
            .name,
        "Chili végé"
    );

    // Changing the copy leaves the original alone.
    recipes::update(
        &pool,
        u,
        c.id,
        RecipePatch {
            items: Some(vec![]),
            steps: Some(vec!["Autre".into()]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let orig = recipes::get(&pool, u, r.id).await.unwrap();
    assert_eq!((orig.items.len(), orig.steps.len()), (2, 2));
    assert_eq!(orig.steps[1].items.len(), 1);

    // Other users cannot copy it.
    assert!(matches!(
        recipes::duplicate(&pool, other, dup(None)).await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        recipes::duplicate(&pool, u, dup(Some(""))).await,
        Err(Error::Validation(_))
    ));
    // A given name must be free.
    assert!(matches!(
        recipes::duplicate(&pool, u, dup(Some("chili végé"))).await,
        Err(Error::Validation(_))
    ));
    assert_eq!(recipes::list(&pool, u).await.unwrap().len(), 4);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn step_lines(pool: PgPool) {
    use pantrium_core::recipes::{DuplicateRecipe, StepDetail, StepItemInput};
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let r = chili(&pool, u).await;
    let (beef, rice) = (r.items[0].id, r.items[1].id);
    let step = |text: &str, items: Vec<(usize, Option<f64>)>| {
        StepInput::Detailed(StepDetail {
            text: text.into(),
            items: items
                .into_iter()
                .map(|(item, quantity)| StepItemInput {
                    item: Some(item),
                    item_id: None,
                    quantity,
                })
                .collect(),
        })
    };
    let set = |steps: Vec<StepInput>| RecipePatch {
        steps: Some(steps),
        ..Default::default()
    };

    let r = recipes::update(
        &pool,
        u,
        r.id,
        set(vec![
            step("Dorer la moitié du bœuf", vec![(0, Some(250.0))]),
            "Plain string step".into(),
            step("Le reste et le riz", vec![(0, Some(250.0)), (1, None)]),
        ]),
    )
    .await
    .unwrap();
    assert_eq!(r.steps[0].items.len(), 1);
    assert_eq!(
        (r.steps[0].items[0].item_id, r.steps[0].items[0].quantity),
        (beef, Some(250.0))
    );
    assert_eq!(r.steps[0].items[0].name, "Bœuf haché 5 %");
    assert!(r.steps[1].items.is_empty());
    assert_eq!(
        r.steps[2]
            .items
            .iter()
            .map(|i| (i.item_id, i.quantity))
            .collect::<Vec<_>>(),
        [(beef, Some(250.0)), (rice, None)]
    );
    assert_eq!(recipes::list(&pool, u).await.unwrap()[0].steps, r.steps);

    // Refused: not a line, more than the line's quantity, twice in a step, zero grams.
    for (bad, why) in [
        (vec![step("x", vec![(2, None)])], "not a line"),
        (vec![step("x", vec![(0, Some(501.0))])], "add up to more"),
        (
            vec![
                step("x", vec![(0, Some(300.0))]),
                step("y", vec![(0, Some(201.0))]),
            ],
            "add up to more",
        ),
        (vec![step("x", vec![(0, None), (0, Some(1.0))])], "twice"),
        (vec![step("x", vec![(0, Some(0.0))])], "must be > 0"),
    ] {
        refused(recipes::update(&pool, u, r.id, set(bad)).await, why).await;
    }
    assert_eq!(recipes::get(&pool, u, r.id).await.unwrap().steps, r.steps);

    // Duplicates keep the step lines (their own).
    let copy = recipes::duplicate(
        &pool,
        u,
        DuplicateRecipe {
            recipe_id: r.id,
            name: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(texts(&copy.steps), texts(&r.steps));
    assert_eq!(copy.steps[2].items.len(), 2);

    // Items and steps in one call: steps refer to the new list (a new line first here).
    let both = recipes::update(
        &pool,
        u,
        copy.id,
        RecipePatch {
            items: Some(vec![
                typed("Oignon", 100.0, [40.0, 1.0, 9.0, 0.1]),
                keep(copy.items[0].id, 500.0),
            ]),
            steps: Some(vec![step("Tout", vec![(0, None), (1, Some(10.0))])]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        both.steps[0]
            .items
            .iter()
            .map(|i| i.name.as_str())
            .collect::<Vec<_>>(),
        ["Oignon", "Bœuf haché 5 %"]
    );

    // Changing the lines alone: the rice leaves the steps, a partial quantity above the new
    // beef quantity becomes the whole quantity, one still within it is kept.
    let r = recipes::update(
        &pool,
        u,
        r.id,
        RecipePatch {
            items: Some(vec![keep(beef, 240.0)]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(texts(&r.steps).len(), 3);
    assert_eq!(r.steps[0].items[0].quantity, None);
    assert_eq!(r.steps[2].items.len(), 1);
    assert_eq!(r.steps[2].items[0].item_id, beef);
    let r = recipes::update(&pool, u, r.id, set(vec![step("a", vec![(0, Some(100.0))])]))
        .await
        .unwrap();
    let r = recipes::update(
        &pool,
        u,
        r.id,
        RecipePatch {
            items: Some(vec![keep(beef, 200.0)]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(r.steps[0].items[0].quantity, Some(100.0));
    // Lines that are not kept leave the steps, even with the same name.
    let r = recipes::update(
        &pool,
        u,
        r.id,
        RecipePatch {
            items: Some(vec![typed(
                "Bœuf haché 5 %",
                200.0,
                [125.0, 21.0, 0.0, 5.0],
            )]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(r.steps[0].items.is_empty());

    // Steps alone may name lines by id; both or neither is refused.
    let line = r.items[0].id;
    let by_id = |q: Option<f64>| {
        patch(
            serde_json::json!({ "steps": [{ "text": "Cuire", "items": [{ "item_id": line, "quantity": q }] }] }),
        )
    };
    let r = recipes::update(&pool, u, r.id, by_id(Some(150.0)))
        .await
        .unwrap();
    assert_eq!(
        (r.steps[0].items[0].item_id, r.steps[0].items[0].quantity),
        (line, Some(150.0))
    );
    refused(
        recipes::update(&pool, u, r.id, patch(serde_json::json!({ "steps": [{ "text": "x", "items": [{ "item": 0, "item_id": line }] }] }))).await,
        "one of them",
    )
    .await;
    refused(
        recipes::update(&pool, u, r.id, patch(serde_json::json!({ "steps": [{ "text": "x", "items": [{ "item": 0 }, { "item_id": line }] }] }))).await,
        "twice",
    )
    .await;
    // A line counted otherwise loses its partial quantities in the steps.
    let r = recipes::update(
        &pool,
        u,
        r.id,
        patch(serde_json::json!({ "items": [{ "id": line, "quantity": 2, "unit": "piece", "kcal": 300, "protein": 50, "carbs": 0, "fat": 12 }] })),
    )
    .await
    .unwrap();
    assert_eq!(r.steps[0].items[0].quantity, None);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn lines_by_piece(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let r = recipes::create(
        &pool,
        u,
        NewRecipe {
            portions: 2.0,
            ..recipe(
                "Riz aux œufs",
                vec![
                    ItemInput {
                        unit: Some(Unit::Piece),
                        ..typed("Œuf", 3.0, [87.0, 7.5, 0.4, 6.0])
                    },
                    typed("Riz", 200.0, [350.0, 7.0, 78.0, 1.0]),
                ],
            )
        },
    )
    .await
    .unwrap();
    // 3 eggs × 87 + 200 g rice × 3.5 = 261 + 700.
    assert_eq!(r.total.kcal, 961.0);
    assert_eq!((r.items[0].unit, r.items[0].quantity), (Unit::Piece, 3.0));
    assert_eq!(r.items[1].unit, Unit::G);

    // The dish description uses each unit.
    let d = recipes::cook(
        &pool,
        u,
        CookRecipe {
            recipe_id: r.id,
            scale: 0.5,
            portions: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(d.description, "1,5 pièces Œuf, 100 g Riz");

    // Step quantities: whole numbers, at most the line's, in its unit.
    refused(
        recipes::update(
            &pool,
            u,
            r.id,
            patch(serde_json::json!({ "steps": [{ "text": "x", "items": [{ "item": 0, "quantity": 0.5 }] }] })),
        )
        .await,
        "whole number",
    )
    .await;
    refused(
        recipes::update(
            &pool,
            u,
            r.id,
            patch(serde_json::json!({ "steps": [{ "text": "Battre", "items": [{ "item": 0, "quantity": 4 }] }] })),
        )
        .await,
        "its 3 pièces",
    )
    .await;

    // A line's unit changes only with values for the new unit.
    let egg = r.items[0].id;
    refused(
        recipes::update(
            &pool,
            u,
            r.id,
            patch(serde_json::json!({ "items": [{ "id": egg, "quantity": 150, "unit": "g" }] })),
        )
        .await,
        "give the values for the new unit",
    )
    .await;
    let r = recipes::update(
        &pool,
        u,
        r.id,
        patch(
            serde_json::json!({ "items": [{ "id": egg, "quantity": 150, "unit": "g",
            "kcal": 145, "protein": 12.5, "carbs": 0.7, "fat": 10 }] }),
        ),
    )
    .await
    .unwrap();
    assert_eq!((r.items[0].unit, r.total.kcal), (Unit::G, 218.0));
}

/// Migration 0007: ingredients with a piece weight become counted by piece, recipes keep their kcal.
#[sqlx::test(migrations = false)]
async fn migration_converts_piece_weights(pool: PgPool) {
    use sqlx::migrate::Migrate;
    let mut conn = pool.acquire().await.unwrap();
    conn.ensure_migrations_table().await.unwrap();
    for m in pantrium_core::MIGRATOR.iter().filter(|m| m.version < 7) {
        conn.apply(m).await.unwrap();
    }
    drop(conn);
    // Schema before 0010: the login column is still `name`.
    let u: uuid::Uuid = sqlx::query_scalar("INSERT INTO users (name) VALUES ('moi') RETURNING id")
        .fetch_one(&pool)
        .await
        .unwrap();
    let mk = |name: &'static str, kcal: f64, piece: Option<f64>| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, uuid::Uuid>(
                "INSERT INTO ingredients (user_id, name, kcal, protein, carbs, fat, piece_g)
                 VALUES ($1, $2, $3, 10, 20, 5, $4) RETURNING id",
            )
            .bind(u)
            .bind(name)
            .bind(kcal)
            .bind(piece)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let onion = mk("Oignon", 40.0, Some(110.0)).await;
    let rice = mk("Riz", 350.0, None).await;
    let recipe: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO recipes (user_id, name, portions) VALUES ($1, 'Riz', 2) RETURNING id",
    )
    .bind(u)
    .fetch_one(&pool)
    .await
    .unwrap();
    for (pos, id, g) in [(0, onion, 150.0), (1, rice, 200.0)] {
        sqlx::query("INSERT INTO recipe_items (recipe_id, position, ingredient_id, grams) VALUES ($1, $2, $3, $4)")
            .bind(recipe)
            .bind(pos)
            .bind(id)
            .bind(g)
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO recipe_steps (recipe_id, position, text) VALUES ($1, 0, 'Cuire')")
        .bind(recipe)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO recipe_step_items (recipe_id, step_position, position, ingredient_id, grams) VALUES ($1, 0, 0, $2, 55)")
        .bind(recipe)
        .bind(onion)
        .execute(&pool)
        .await
        .unwrap();
    // 150 g onion × 0.4 + 200 g rice × 3.5 = 60 + 700.
    let before = 760.0;

    let mut conn = pool.acquire().await.unwrap();
    for m in pantrium_core::MIGRATOR.iter().filter(|m| m.version >= 7) {
        conn.apply(m).await.unwrap();
    }
    drop(conn);
    let r = recipes::get(&pool, u, recipe).await.unwrap();
    assert_eq!(r.total.kcal, before);
    assert_eq!(r.items[0].unit, Unit::Piece);
    assert!((r.items[0].quantity - 150.0 / 110.0).abs() < 1e-9);
    assert_eq!((r.items[1].unit, r.items[1].quantity), (Unit::G, 200.0));
    assert_eq!(r.steps[0].items[0].quantity, Some(0.5));
    // Since 0015 both are own foods (typed, not from the reference table), copied into the lines.
    let o = own_foods::get(&pool, u, onion).await.unwrap();
    assert_eq!((o.unit, o.kcal, o.protein), (Unit::Piece, 44.0, 11.0));
    let rr = own_foods::get(&pool, u, rice).await.unwrap();
    assert_eq!((rr.unit, rr.kcal), (Unit::G, 350.0));
    assert_eq!(r.items[0].own_food.as_ref().map(|f| f.id), Some(onion));
    assert_eq!(r.items[0].per_unit.kcal, 44.0);
}

/// Migration 0015: lines copy their ingredient's values, step mentions follow the lines,
/// ingredients copied from the reference table go, the others become own foods.
#[sqlx::test(migrations = false)]
async fn migration_copies_ingredients_into_lines(pool: PgPool) {
    use sqlx::migrate::Migrate;
    let mut conn = pool.acquire().await.unwrap();
    conn.ensure_migrations_table().await.unwrap();
    for m in pantrium_core::MIGRATOR.iter().filter(|m| m.version < 15) {
        conn.apply(m).await.unwrap();
    }
    drop(conn);
    let u: Uuid =
        sqlx::query_scalar("INSERT INTO users (email) VALUES ('moi@exemple.fr') RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query(
        "INSERT INTO foods (id, name, name_key, food_group, kcal, protein, carbs, fat, incomplete)
                 VALUES (3, 'Œuf, cru', 'oeuf, cru', 'oeufs', 140, 12.5, 0.5, 10, false)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mk = |name: &'static str,
              unit: &'static str,
              kcal: f64,
              food: Option<i32>,
              piece: Option<f64>| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO ingredients (user_id, name, unit, kcal, protein, carbs, fat, food_id, piece_grams)
                 VALUES ($1, $2, $3::ingredient_unit, $4, 10, 20, 5, $5, $6) RETURNING id",
            )
            .bind(u)
            .bind(name)
            .bind(unit)
            .bind(kcal)
            .bind(food)
            .bind(piece)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let egg = mk("Œuf", "piece", 70.0, Some(3), Some(50.0)).await;
    let skyr = mk("Skyr", "g", 60.0, None, None).await;
    let unused = mk("Riz", "g", 350.0, Some(3), None).await;
    let recipe: Uuid = sqlx::query_scalar(
        "INSERT INTO recipes (user_id, name, portions) VALUES ($1, 'Bol', 2) RETURNING id",
    )
    .bind(u)
    .fetch_one(&pool)
    .await
    .unwrap();
    // The skyr twice (as allowed before), the egg once.
    for (pos, id, q) in [(0, egg, 3.0), (1, skyr, 100.0), (2, skyr, 50.0)] {
        sqlx::query("INSERT INTO recipe_items (recipe_id, position, ingredient_id, quantity) VALUES ($1, $2, $3, $4)")
            .bind(recipe)
            .bind(pos)
            .bind(id)
            .bind(q)
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO recipe_steps (recipe_id, position, text) VALUES ($1, 0, 'Battre'), ($1, 1, 'Servir')")
        .bind(recipe)
        .execute(&pool)
        .await
        .unwrap();
    // Step mentions: 2 eggs, then 120 g of skyr (more than its first line).
    for (step, pos, id, q) in [(0, 0, egg, Some(2.0)), (1, 0, skyr, Some(120.0))] {
        sqlx::query("INSERT INTO recipe_step_items (recipe_id, step_position, position, ingredient_id, quantity) VALUES ($1, $2, $3, $4, $5)")
            .bind(recipe)
            .bind(step)
            .bind(pos)
            .bind(id)
            .bind(q)
            .execute(&pool)
            .await
            .unwrap();
    }
    // 3 × 70 + 150 g × 0.6.
    let before = 300.0;

    let mut conn = pool.acquire().await.unwrap();
    for m in pantrium_core::MIGRATOR.iter().filter(|m| m.version >= 15) {
        conn.apply(m).await.unwrap();
    }
    drop(conn);
    let r = recipes::get(&pool, u, recipe).await.unwrap();
    assert_eq!(r.total.kcal, before);
    let [e, s1, s2] = &r.items[..] else {
        panic!("{:?}", r.items)
    };
    assert_eq!(
        (e.name.as_str(), e.unit, e.per_unit.kcal, e.quantity),
        ("Œuf", Unit::Piece, 70.0, 3.0)
    );
    assert_eq!(
        (
            e.food.as_ref().map(|f| f.id),
            e.piece_grams,
            e.own_food.is_none()
        ),
        (Some(3), Some(50.0), true)
    );
    assert_eq!(
        (s1.name.as_str(), s1.quantity, s2.quantity),
        ("Skyr", 100.0, 50.0)
    );
    assert_eq!(s1.own_food.as_ref().map(|f| f.id), Some(skyr));
    assert!(!e.edited && !s1.edited);
    assert_eq!(
        (r.steps[0].items[0].item_id, r.steps[0].items[0].quantity),
        (e.id, Some(2.0))
    );
    assert_eq!(
        (r.steps[1].items[0].item_id, r.steps[1].items[0].quantity),
        (s1.id, None)
    );
    // Only the typed ingredient is left, as an own food.
    let left: Vec<Uuid> = own_foods::list(&pool, u)
        .await
        .unwrap()
        .into_iter()
        .map(|f| f.id)
        .collect();
    assert_eq!(left, [skyr]);
    assert!(own_foods::get(&pool, u, unused).await.is_err());
    // The refreshed egg still copies the reference food per piece.
    let r = recipes::refresh_item(&pool, u, recipe, e.id).await.unwrap();
    assert_eq!(r.items[0].per_unit.kcal, 70.0);
}
