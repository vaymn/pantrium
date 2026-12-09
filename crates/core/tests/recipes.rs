use pantrium_core::ingredients::{self, NewIngredient};
use pantrium_core::recipes::{self, CookRecipe, ItemInput, NewRecipe, Step, StepInput};
use pantrium_core::{dishes, users, Error};
use sqlx::PgPool;
use uuid::Uuid;

fn texts(steps: &[Step]) -> Vec<&str> {
    steps.iter().map(|s| s.text.as_str()).collect()
}

fn ing(name: &str, kcal: f64, p: f64, c: f64, f: f64) -> NewIngredient {
    NewIngredient {
        name: name.into(),
        kcal,
        protein: p,
        carbs: c,
        fat: f,
        unit: Default::default(),
    }
}

async fn chili(pool: &PgPool, u: Uuid) -> recipes::Recipe {
    let beef = ingredients::create(pool, u, ing("Bœuf haché 5 %", 125.0, 21.0, 0.0, 5.0))
        .await
        .unwrap();
    let rice = ingredients::create(pool, u, ing("Riz cru", 350.0, 7.0, 78.0, 1.0))
        .await
        .unwrap();
    let r = NewRecipe {
        name: "Chili".into(),
        description: String::new(),
        portions: 4.0,
        default_slot: None,
        steps: vec![],
        items: vec![
            ItemInput {
                ingredient_id: beef.id,
                quantity: 500.0,
            },
            ItemInput {
                ingredient_id: rice.id,
                quantity: 300.0,
            },
        ],
    };
    recipes::create(pool, u, r).await.unwrap()
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn ingredient_rules(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let other = users::ensure_user(&pool, "autre").await.unwrap();
    ingredients::create(&pool, u, ing("Riz", 350.0, 7.0, 78.0, 1.0))
        .await
        .unwrap();
    // Names are unique per user, case-insensitively, but other users may reuse them.
    assert!(matches!(
        ingredients::create(&pool, u, ing("riz", 1.0, 0.0, 0.0, 0.0)).await,
        Err(Error::Conflict(_))
    ));
    ingredients::create(&pool, other, ing("Riz", 350.0, 7.0, 78.0, 1.0))
        .await
        .unwrap();
    // Impossible values per 100 g are refused.
    assert!(matches!(
        ingredients::create(&pool, u, ing("Faux", 100.0, 120.0, 0.0, 0.0)).await,
        Err(Error::Validation(_))
    ));
    assert_eq!(ingredients::list(&pool, other).await.unwrap().len(), 1);

    // Accents and ligatures do not make another name (#165), on create and on rename.
    let oeufs = ingredients::create(&pool, u, ing("Œufs", 140.0, 12.5, 0.5, 10.0))
        .await
        .unwrap();
    for dup in ["oeufs", "OEUFS ", "Œufs"] {
        assert!(matches!(
            ingredients::create(&pool, u, ing(dup, 1.0, 0.0, 0.0, 0.0)).await,
            Err(Error::Conflict(_))
        ));
    }
    let creme = ingredients::create(&pool, u, ing("Creme", 300.0, 2.0, 3.0, 30.0))
        .await
        .unwrap();
    let rename = |name: &str| ingredients::IngredientPatch {
        name: Some(name.into()),
        ..Default::default()
    };
    assert!(matches!(
        ingredients::update(&pool, u, creme.id, rename("oeufs")).await,
        Err(Error::Conflict(_))
    ));
    // Renaming to its own name with other accents is fine.
    let creme = ingredients::update(&pool, u, creme.id, rename("Crème"))
        .await
        .unwrap();
    assert_eq!(creme.name, "Crème");
    // Concurrent creations of the same name: exactly one wins.
    let (a, b) = tokio::join!(
        ingredients::create(&pool, u, ing("Pâtes", 350.0, 12.0, 70.0, 1.5)),
        ingredients::create(&pool, u, ing("pates", 350.0, 12.0, 70.0, 1.5)),
    );
    assert!(a.is_ok() != b.is_ok());
    assert!(ingredients::delete(&pool, u, oeufs.id).await.is_ok());

    // Recipe quantities: ≤ 100 000 g, ≤ 1 000 pieces (#166).
    let mut egg = ing("Œuf entier", 70.0, 6.0, 0.5, 5.0);
    egg.unit = ingredients::Unit::Piece;
    let egg = ingredients::create(&pool, u, egg).await.unwrap();
    let flour = ingredients::create(&pool, u, ing("Farine", 350.0, 10.0, 72.0, 1.0))
        .await
        .unwrap();
    let recipe = |id, quantity| NewRecipe {
        name: format!("Test {quantity}"),
        description: String::new(),
        portions: 1.0,
        default_slot: None,
        steps: vec![],
        items: vec![ItemInput {
            ingredient_id: id,
            quantity,
        }],
    };
    recipes::create(&pool, u, recipe(flour.id, 100_000.0))
        .await
        .unwrap();
    recipes::create(&pool, u, recipe(egg.id, 1000.0))
        .await
        .unwrap();
    for (id, q) in [(flour.id, 100_001.0), (egg.id, 1001.0)] {
        assert!(matches!(
            recipes::create(&pool, u, recipe(id, q)).await,
            Err(Error::Validation(_))
        ));
    }

    // Near-duplicates created before the rule: each can still be edited, name sent unchanged.
    for name in ["Lait", "Laït"] {
        sqlx::query("INSERT INTO ingredients (user_id, name, unit, kcal, protein, carbs, fat) VALUES ($1, $2, 'g', 47, 3, 5, 1.5)")
            .bind(u)
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
    }
    for i in ingredients::list(&pool, u).await.unwrap() {
        if i.name.starts_with("La") {
            let p = ingredients::IngredientPatch {
                name: Some(i.name.clone()),
                kcal: Some(48.0),
                ..Default::default()
            };
            assert_eq!(
                ingredients::update(&pool, u, i.id, p).await.unwrap().kcal,
                48.0
            );
        }
    }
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
    assert_eq!(r.items[0].ingredient, "Bœuf haché 5 %");

    // Ingredients in use cannot be deleted; changing them changes the recipe.
    let beef = r.items[0].ingredient_id;
    assert!(matches!(
        ingredients::delete(&pool, u, beef).await,
        Err(Error::Validation(_))
    ));
    ingredients::update(
        &pool,
        u,
        beef,
        serde_json::from_str(r#"{"kcal": 150}"#).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        recipes::get(&pool, u, r.id).await.unwrap().total.kcal,
        1800.0
    );

    // items replaces the whole list.
    let p = serde_json::from_value(
        serde_json::json!({ "items": [{ "ingredient_id": beef, "quantity": 100 }] }),
    )
    .unwrap();
    let r2 = recipes::update(&pool, u, r.id, p).await.unwrap();
    assert_eq!((r2.items.len(), r2.total.kcal), (1, 150.0));
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn foreign_ingredients_are_rejected(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let other = users::ensure_user(&pool, "autre").await.unwrap();
    let theirs = ingredients::create(&pool, other, ing("Riz", 350.0, 7.0, 78.0, 1.0))
        .await
        .unwrap();
    let r = NewRecipe {
        name: "Vol".into(),
        description: String::new(),
        portions: 1.0,
        default_slot: None,
        steps: vec![],
        items: vec![ItemInput {
            ingredient_id: theirs.id,
            quantity: 100.0,
        }],
    };
    assert!(matches!(
        recipes::create(&pool, u, r).await,
        Err(Error::Validation(_))
    ));
    assert!(
        recipes::list(&pool, u).await.unwrap().is_empty(),
        "the failed recipe must not be left behind"
    );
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
    chili(&pool, u).await;
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(u)
        .execute(&pool)
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM ingredients")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn steps_are_ordered_replaced_and_validated(pool: PgPool) {
    use pantrium_core::recipes::RecipePatch;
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
    use pantrium_core::recipes::{DuplicateRecipe, RecipePatch};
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
            steps: Some(vec!["Dorer".into(), "Mijoter".into()]),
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
        (&c.description, c.portions, c.default_slot, &c.steps),
        (&r.description, r.portions, r.default_slot, &r.steps)
    );
    assert_eq!(
        c.items
            .iter()
            .map(|i| (i.ingredient_id, i.quantity))
            .collect::<Vec<_>>(),
        r.items
            .iter()
            .map(|i| (i.ingredient_id, i.quantity))
            .collect::<Vec<_>>()
    );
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
async fn step_ingredients(pool: PgPool) {
    use pantrium_core::recipes::{DuplicateRecipe, RecipePatch, StepDetail, StepItemInput};
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let r = chili(&pool, u).await;
    let (beef, rice) = (r.items[0].ingredient_id, r.items[1].ingredient_id);
    let step = |text: &str, items: Vec<(uuid::Uuid, Option<f64>)>| {
        StepInput::Detailed(StepDetail {
            text: text.into(),
            items: items
                .into_iter()
                .map(|(ingredient_id, quantity)| StepItemInput {
                    ingredient_id,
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
            step("Dorer la moitié du bœuf", vec![(beef, Some(250.0))]),
            "Plain string step".into(),
            step(
                "Le reste et le riz",
                vec![(beef, Some(250.0)), (rice, None)],
            ),
        ]),
    )
    .await
    .unwrap();
    assert_eq!(r.steps[0].items.len(), 1);
    assert_eq!(
        (
            r.steps[0].items[0].ingredient_id,
            r.steps[0].items[0].quantity
        ),
        (beef, Some(250.0))
    );
    assert_eq!(r.steps[0].items[0].ingredient, "Bœuf haché 5 %");
    assert!(r.steps[1].items.is_empty());
    assert_eq!(
        r.steps[2]
            .items
            .iter()
            .map(|i| (i.ingredient_id, i.quantity))
            .collect::<Vec<_>>(),
        [(beef, Some(250.0)), (rice, None)]
    );
    assert_eq!(recipes::list(&pool, u).await.unwrap()[0].steps, r.steps);

    // Refused: not in the recipe, more than the recipe's quantity, twice in a step, zero grams.
    let foreign = ingredients::create(&pool, u, ing("Sel", 0.0, 0.0, 0.0, 0.0))
        .await
        .unwrap()
        .id;
    for (bad, why) in [
        (vec![step("x", vec![(foreign, None)])], "not in the recipe"),
        (vec![step("x", vec![(beef, Some(501.0))])], "add up to more"),
        (
            vec![
                step("x", vec![(beef, Some(300.0))]),
                step("y", vec![(beef, Some(201.0))]),
            ],
            "add up to more",
        ),
        (
            vec![step("x", vec![(beef, None), (beef, Some(1.0))])],
            "twice",
        ),
        (vec![step("x", vec![(beef, Some(0.0))])], "must be > 0"),
    ] {
        match recipes::update(&pool, u, r.id, set(bad)).await {
            Err(Error::Validation(m)) => assert!(m.contains(why), "{m} should say {why}"),
            other => panic!("expected a validation error ({why}), got {other:?}"),
        }
    }
    assert_eq!(recipes::get(&pool, u, r.id).await.unwrap().steps, r.steps);

    // Duplicates keep the step ingredients.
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
    assert_eq!(copy.steps, r.steps);

    // Changing the ingredient list alone: rice leaves the steps, a partial quantity above the
    // new beef quantity becomes the whole quantity, one still within it is kept.
    let r = recipes::update(
        &pool,
        u,
        r.id,
        RecipePatch {
            items: Some(vec![ItemInput {
                ingredient_id: beef,
                quantity: 240.0,
            }]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(texts(&r.steps).len(), 3);
    assert_eq!(r.steps[0].items[0].quantity, None);
    assert_eq!(r.steps[2].items.len(), 1);
    assert_eq!(r.steps[2].items[0].ingredient_id, beef);
    let r = recipes::update(
        &pool,
        u,
        r.id,
        set(vec![step("a", vec![(beef, Some(100.0))])]),
    )
    .await
    .unwrap();
    let r = recipes::update(
        &pool,
        u,
        r.id,
        RecipePatch {
            items: Some(vec![ItemInput {
                ingredient_id: beef,
                quantity: 200.0,
            }]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(r.steps[0].items[0].quantity, Some(100.0));
    // The copy was not touched.
    assert_eq!(
        recipes::get(&pool, u, copy.id).await.unwrap().steps[2]
            .items
            .len(),
        2
    );
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn ingredients_by_piece(pool: PgPool) {
    use pantrium_core::ingredients::Unit;
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let egg = ingredients::create(
        &pool,
        u,
        NewIngredient {
            unit: Unit::Piece,
            ..ing("Œuf", 87.0, 7.5, 0.4, 6.0)
        },
    )
    .await
    .unwrap();
    // Per piece, limits are wider than per 100 g (a 120 g protein value is fine for a whole piece).
    ingredients::create(
        &pool,
        u,
        NewIngredient {
            unit: Unit::Piece,
            ..ing("Rôti", 1500.0, 120.0, 0.0, 90.0)
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        ingredients::create(
            &pool,
            u,
            NewIngredient {
                unit: Unit::Piece,
                ..ing("Trop", 2001.0, 0.0, 0.0, 0.0)
            }
        )
        .await,
        Err(Error::Validation(_))
    ));
    let rice = ingredients::create(&pool, u, ing("Riz", 350.0, 7.0, 78.0, 1.0))
        .await
        .unwrap();
    let r = recipes::create(
        &pool,
        u,
        NewRecipe {
            name: "Riz aux œufs".into(),
            description: String::new(),
            portions: 2.0,
            default_slot: None,
            steps: vec![],
            items: vec![
                ItemInput {
                    ingredient_id: egg.id,
                    quantity: 3.0,
                },
                ItemInput {
                    ingredient_id: rice.id,
                    quantity: 200.0,
                },
            ],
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

    // Quantities are whole numbers, of grams or of pieces, in the list and in the steps.
    for bad in [
        serde_json::json!({ "items": [{ "ingredient_id": egg.id, "quantity": 1.5 }] }),
        serde_json::json!({ "items": [{ "ingredient_id": rice.id, "quantity": 12.5 }] }),
        serde_json::json!({ "steps": [{ "text": "x", "items": [{ "ingredient_id": egg.id, "quantity": 0.5 }] }] }),
    ] {
        match recipes::update(&pool, u, r.id, serde_json::from_value(bad.clone()).unwrap()).await {
            Err(Error::Validation(m)) => assert!(m.contains("whole number"), "{bad}: {m}"),
            other => panic!("expected a refusal for {bad}, got {other:?}"),
        }
    }

    // Step quantities over the recipe's are refused, in the ingredient's unit.
    let over = serde_json::from_value(serde_json::json!({
        "steps": [{ "text": "Battre", "items": [{ "ingredient_id": egg.id, "quantity": 4 }] }]
    }))
    .unwrap();
    match recipes::update(&pool, u, r.id, over).await {
        Err(Error::Validation(m)) => assert!(m.contains("recipe's 3 pièces"), "{m}"),
        other => panic!("expected a refusal, got {other:?}"),
    }

    // A value above the limits (possible after migration 0007) does not block other changes.
    sqlx::query("UPDATE ingredients SET kcal = 2500 WHERE id = $1")
        .bind(egg.id)
        .execute(&pool)
        .await
        .unwrap();
    let renamed = ingredients::update(
        &pool,
        u,
        egg.id,
        serde_json::from_str(r#"{"name": "Gros œuf"}"#).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!((renamed.name.as_str(), renamed.kcal), ("Gros œuf", 2500.0));
    assert!(matches!(
        ingredients::update(
            &pool,
            u,
            egg.id,
            serde_json::from_str(r#"{"kcal": 2500}"#).unwrap()
        )
        .await,
        Err(Error::Validation(_))
    ));
    sqlx::query("UPDATE ingredients SET kcal = 87 WHERE id = $1")
        .bind(egg.id)
        .execute(&pool)
        .await
        .unwrap();

    // The unit of an ingredient in use cannot change; an unused one can.
    let to_g = serde_json::from_str(r#"{"unit": "g", "kcal": 145}"#).unwrap();
    match ingredients::update(&pool, u, egg.id, to_g).await {
        Err(Error::Validation(m)) => assert!(m.contains("unit cannot change"), "{m}"),
        other => panic!("expected a refusal, got {other:?}"),
    }
    let free = ingredients::create(&pool, u, ing("Citron", 29.0, 1.1, 9.3, 0.3))
        .await
        .unwrap();
    let to_piece = serde_json::from_str(r#"{"unit": "piece", "kcal": 17}"#).unwrap();
    let c = ingredients::update(&pool, u, free.id, to_piece)
        .await
        .unwrap();
    assert_eq!((c.unit, c.kcal), (Unit::Piece, 17.0));
    // Switching to grams while keeping macros above the per-100 g limits is refused.
    let back = serde_json::from_str(r#"{"unit": "g"}"#).unwrap();
    let roast = ingredients::list(&pool, u)
        .await
        .unwrap()
        .into_iter()
        .find(|i| i.name == "Rôti")
        .unwrap();
    assert!(matches!(
        ingredients::update(&pool, u, roast.id, back).await,
        Err(Error::Validation(_))
    ));
}

/// Migration 0007: ingredients with a piece weight become counted by piece, recipes keep their kcal.
#[sqlx::test(migrations = false)]
async fn migration_converts_piece_weights(pool: PgPool) {
    use pantrium_core::ingredients::Unit;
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
    let o = ingredients::get(&pool, u, onion).await.unwrap();
    assert_eq!((o.unit, o.kcal, o.protein), (Unit::Piece, 44.0, 11.0));
    let rr = ingredients::get(&pool, u, rice).await.unwrap();
    assert_eq!((rr.unit, rr.kcal), (Unit::G, 350.0));
}
