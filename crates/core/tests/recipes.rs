use pantrium_core::ingredients::{self, NewIngredient};
use pantrium_core::recipes::{self, CookRecipe, ItemInput, NewRecipe};
use pantrium_core::{dishes, users, Error};
use sqlx::PgPool;
use uuid::Uuid;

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
