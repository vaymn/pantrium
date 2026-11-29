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
        piece_g: None,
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
                grams: 500.0,
            },
            ItemInput {
                ingredient_id: rice.id,
                grams: 300.0,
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
        Err(Error::Validation(_))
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
        serde_json::json!({ "items": [{ "ingredient_id": beef, "grams": 100 }] }),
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
            grams: 100.0,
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
    let u = users::ensure_user(&pool, "moi").await.unwrap();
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
            .map(|i| (i.ingredient_id, i.grams))
            .collect::<Vec<_>>(),
        r.items
            .iter()
            .map(|i| (i.ingredient_id, i.grams))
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
                .map(|(ingredient_id, grams)| StepItemInput {
                    ingredient_id,
                    grams,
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
        (r.steps[0].items[0].ingredient_id, r.steps[0].items[0].grams),
        (beef, Some(250.0))
    );
    assert_eq!(r.steps[0].items[0].ingredient, "Bœuf haché 5 %");
    assert!(r.steps[1].items.is_empty());
    assert_eq!(
        r.steps[2]
            .items
            .iter()
            .map(|i| (i.ingredient_id, i.grams))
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
                grams: 240.0,
            }]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(texts(&r.steps).len(), 3);
    assert_eq!(r.steps[0].items[0].grams, None);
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
                grams: 200.0,
            }]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(r.steps[0].items[0].grams, Some(100.0));
    // The copy was not touched.
    assert_eq!(
        recipes::get(&pool, u, copy.id).await.unwrap().steps[2]
            .items
            .len(),
        2
    );
}
