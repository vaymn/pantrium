use chrono::NaiveDate;
use pantrium_core::dishes::{self, DishKind, EatDish, MacrosFor, NewDish};
use pantrium_core::{meals, model::Slot, users, Error};
use sqlx::PgPool;

fn day() -> NaiveDate {
    "2026-11-28".parse().unwrap()
}

fn soup(portions: f64) -> NewDish {
    NewDish {
        kind: DishKind::Batch,
        name: "Soupe".into(),
        description: "2 kg de légumes".into(),
        default_slot: Some(Slot::Dinner),
        portions: Some(portions),
        macros_for: MacrosFor::Total,
        kcal: 1200.0,
        protein: 40.0,
        carbs: 160.0,
        fat: 48.0,
    }
}

fn eat(dish_id: uuid::Uuid, portions: f64) -> EatDish {
    EatDish {
        dish_id,
        day: day(),
        slot: None,
        portions,
        note: None,
    }
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn batch_totals_are_divided_per_portion(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let d = dishes::create(&pool, u, soup(4.0)).await.unwrap();
    assert_eq!(
        (d.kcal, d.protein, d.portions_left, d.available),
        (300.0, 10.0, Some(4.0), true)
    );
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn eating_counts_down_and_deleting_restores(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let d = dishes::create(&pool, u, soup(4.0)).await.unwrap();

    let e = dishes::eat(&pool, u, eat(d.id, 1.5)).await.unwrap();
    assert_eq!(e.dish.portions_left, Some(2.5));
    assert_eq!(
        (e.meal.kcal, e.meal.slot, e.meal.portions),
        (450.0, Slot::Dinner, Some(1.5))
    );
    assert!(e.dish.last_used_at.is_some());

    let over = dishes::eat(&pool, u, eat(d.id, 3.0)).await;
    assert!(matches!(over, Err(Error::Validation(_))));
    assert!(matches!(
        dishes::eat(&pool, u, eat(d.id, 0.3)).await,
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        dishes::eat(&pool, u, eat(d.id, 0.0)).await,
        Err(Error::Validation(_))
    ));
    // A failed eat must not leave a meal behind.
    assert_eq!(meals::list_day(&pool, u, day()).await.unwrap().len(), 1);

    let last = dishes::eat(&pool, u, eat(d.id, 2.5)).await.unwrap();
    assert_eq!(last.dish.portions_left, Some(0.0));
    assert!(!last.dish.available);

    meals::delete(&pool, u, e.meal.id).await.unwrap();
    assert_eq!(
        dishes::get(&pool, u, d.id).await.unwrap().portions_left,
        Some(1.5)
    );
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn restore_is_capped_at_total(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let d = dishes::create(&pool, u, soup(4.0)).await.unwrap();
    let e = dishes::eat(&pool, u, eat(d.id, 1.0)).await.unwrap();
    // Stock refilled by hand, then the meal is deleted.
    dishes::update(
        &pool,
        u,
        d.id,
        serde_json::from_str(r#"{"portions_left": 4}"#).unwrap(),
    )
    .await
    .unwrap();
    meals::delete(&pool, u, e.meal.id).await.unwrap();
    assert_eq!(
        dishes::get(&pool, u, d.id).await.unwrap().portions_left,
        Some(4.0)
    );
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn recurring_dishes_have_no_counter(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let mut n = soup(4.0);
    n.kind = DishKind::Recurring;
    assert!(matches!(
        dishes::create(&pool, u, n.clone()).await,
        Err(Error::Validation(_))
    ));
    n.portions = None;
    n.macros_for = MacrosFor::Portion;
    n.default_slot = None;
    let d = dishes::create(&pool, u, n).await.unwrap();
    assert_eq!(d.kcal, 1200.0);

    // No usual slot: the slot must be given.
    assert!(matches!(
        dishes::eat(&pool, u, eat(d.id, 1.0)).await,
        Err(Error::Validation(_))
    ));
    let e = dishes::eat(
        &pool,
        u,
        EatDish {
            slot: Some(Slot::Breakfast),
            ..eat(d.id, 2.0)
        },
    )
    .await
    .unwrap();
    assert_eq!(
        (e.meal.kcal, e.dish.portions_left, e.dish.available),
        (2400.0, None, true)
    );
    let bad = dishes::update(
        &pool,
        u,
        d.id,
        serde_json::from_str(r#"{"portions_left": 2}"#).unwrap(),
    )
    .await;
    assert!(matches!(bad, Err(Error::Validation(_))));
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn update_and_scoping(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let other = users::ensure_user(&pool, "autre").await.unwrap();
    let d = dishes::create(&pool, u, soup(4.0)).await.unwrap();

    let d2 = dishes::update(
        &pool,
        u,
        d.id,
        serde_json::from_str(r#"{"portions": 2, "default_slot": null}"#).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        (d2.portions, d2.portions_left, d2.default_slot),
        (Some(2.0), Some(2.0), None)
    );
    let too_many = dishes::update(
        &pool,
        u,
        d.id,
        serde_json::from_str(r#"{"portions_left": 3}"#).unwrap(),
    )
    .await;
    assert!(matches!(too_many, Err(Error::Validation(_))));

    assert!(matches!(
        dishes::eat(
            &pool,
            other,
            EatDish {
                slot: Some(Slot::Lunch),
                ..eat(d.id, 1.0)
            }
        )
        .await,
        Err(Error::NotFound)
    ));
    assert!(dishes::list(&pool, other).await.unwrap().is_empty());

    let e = dishes::eat(&pool, u, eat(d.id, 1.0)).await;
    assert!(e.is_err(), "no slot and default cleared");
    let e = dishes::eat(
        &pool,
        u,
        EatDish {
            slot: Some(Slot::Lunch),
            ..eat(d.id, 1.0)
        },
    )
    .await
    .unwrap();
    dishes::delete(&pool, u, d.id).await.unwrap();
    let kept = meals::get(&pool, u, e.meal.id).await.unwrap();
    assert_eq!(kept.dish_id, None);
}
