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

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn per_portion_values_are_not_rounded(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let mut n = soup(6.0);
    n.kcal = 1000.0;
    n.protein = 100.0;
    let d = dishes::create(&pool, u, n).await.unwrap();
    assert!(
        (d.protein * 6.0 - 100.0).abs() < 1e-9,
        "totals must add back up"
    );
    let e = dishes::eat(&pool, u, eat(d.id, 6.0)).await.unwrap();
    assert_eq!((e.meal.kcal, e.meal.protein), (1000.0, 100.0));
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn update_without_stock_keeps_current_stock(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let d = dishes::create(&pool, u, soup(4.0)).await.unwrap();
    dishes::eat(&pool, u, eat(d.id, 1.0)).await.unwrap();
    // A rename after an eat must not bring the stock back.
    let r = dishes::update(
        &pool,
        u,
        d.id,
        serde_json::from_str(r#"{"name": "Soupe maison"}"#).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        (r.name.as_str(), r.portions_left),
        ("Soupe maison", Some(3.0))
    );
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn concurrent_eats_never_overdraw(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let d = dishes::create(&pool, u, soup(3.0)).await.unwrap();
    let tasks: Vec<_> = (0..6)
        .map(|_| {
            let pool = pool.clone();
            tokio::spawn(async move { dishes::eat(&pool, u, eat(d.id, 1.0)).await.is_ok() })
        })
        .collect();
    let mut ok = 0;
    for t in tasks {
        ok += t.await.unwrap() as i32;
    }
    assert_eq!(ok, 3);
    assert_eq!(
        dishes::get(&pool, u, d.id).await.unwrap().portions_left,
        Some(0.0)
    );
    assert_eq!(meals::list_day(&pool, u, day()).await.unwrap().len(), 3);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn adjust_stock_is_relative_and_clamped(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let d = dishes::create(&pool, u, soup(4.0)).await.unwrap();
    dishes::eat(&pool, u, eat(d.id, 2.0)).await.unwrap();
    assert_eq!(
        dishes::adjust_stock(&pool, u, d.id, 1.0)
            .await
            .unwrap()
            .portions_left,
        Some(3.0)
    );
    assert_eq!(
        dishes::adjust_stock(&pool, u, d.id, 5.0)
            .await
            .unwrap()
            .portions_left,
        Some(4.0)
    );
    assert_eq!(
        dishes::adjust_stock(&pool, u, d.id, -10.0)
            .await
            .unwrap()
            .portions_left,
        Some(0.0)
    );
    assert!(matches!(
        dishes::adjust_stock(&pool, u, d.id, 0.3).await,
        Err(Error::Validation(_))
    ));

    let mut r = soup(4.0);
    r.kind = DishKind::Recurring;
    r.portions = None;
    r.macros_for = MacrosFor::Portion;
    let rec = dishes::create(&pool, u, r).await.unwrap();
    assert!(matches!(
        dishes::adjust_stock(&pool, u, rec.id, 1.0).await,
        Err(Error::Validation(_))
    ));
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn portions_and_per_portion_macros_are_bounded(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    dishes::create(&pool, u, soup(1000.0)).await.unwrap();
    assert!(matches!(
        dishes::create(&pool, u, soup(1000.5)).await,
        Err(pantrium_core::Error::Validation(_))
    ));
    // Totals are divided first: 30 000 kcal for 2 portions is 15 000 a portion, fine.
    let mut big = soup(2.0);
    big.kcal = 30_000.0;
    dishes::create(&pool, u, big.clone()).await.unwrap();
    big.portions = Some(1.0);
    assert!(matches!(
        dishes::create(&pool, u, big).await,
        Err(pantrium_core::Error::Validation(_))
    ));
    // Patches and eating are bounded too.
    let d = dishes::create(&pool, u, soup(4.0)).await.unwrap();
    let patch = |kcal, portions_left| dishes::DishPatch {
        kcal,
        portions_left,
        ..Default::default()
    };
    dishes::update(&pool, u, d.id, patch(Some(20_000.0), None))
        .await
        .unwrap();
    for bad in [patch(Some(20_001.0), None), patch(None, Some(1000.5))] {
        assert!(matches!(
            dishes::update(&pool, u, d.id, bad).await,
            Err(pantrium_core::Error::Validation(_))
        ));
    }
    assert!(matches!(
        dishes::eat(&pool, u, eat(d.id, 1000.5)).await,
        Err(pantrium_core::Error::Validation(_))
    ));
}
