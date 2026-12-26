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

/// Moves the dish's and the setting's dates back, as if `hours` had passed.
async fn wait_hours(pool: &PgPool, hours: i32) {
    for q in [
        "UPDATE dishes SET emptied_at = emptied_at - make_interval(hours => $1)",
        "UPDATE users SET dishes_cleanup_since = dishes_cleanup_since - make_interval(hours => $1)",
    ] {
        sqlx::query(q).bind(hours).execute(pool).await.unwrap();
    }
}

const ON: dishes::Cleanup = dishes::Cleanup { enabled: true };

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn emptied_batches_are_deleted_after_48_hours(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let other = users::ensure_user(&pool, "autre").await.unwrap();
    assert!(!dishes::cleanup(&pool, u).await.unwrap().enabled);
    assert!(dishes::set_cleanup(&pool, u, ON).await.unwrap().enabled);
    let empty = dishes::create(&pool, u, soup(1.0)).await.unwrap();
    let left = dishes::create(&pool, u, soup(2.0)).await.unwrap();
    let recurring = NewDish {
        kind: DishKind::Recurring,
        portions: None,
        macros_for: MacrosFor::Portion,
        ..soup(1.0)
    };
    let recurring = dishes::create(&pool, u, recurring).await.unwrap();
    // The other user has not switched it on.
    let theirs = dishes::create(&pool, other, soup(1.0)).await.unwrap();
    let eaten = dishes::eat(&pool, u, eat(empty.id, 1.0)).await.unwrap();
    for d in [&left, &recurring] {
        let e = dishes::eat(&pool, u, eat(d.id, 1.0)).await.unwrap();
        assert_eq!(e.dish.deletes_at, None);
    }
    let e = dishes::eat(&pool, other, eat(theirs.id, 1.0))
        .await
        .unwrap();
    assert_eq!(e.dish.deletes_at, None);
    let due = eaten.dish.deletes_at.unwrap() - chrono::Utc::now();
    assert!((47 * 60 + 58..=48 * 60).contains(&due.num_minutes()));

    wait_hours(&pool, 47).await;
    assert_eq!(dishes::delete_emptied(&pool).await.unwrap(), 0);
    wait_hours(&pool, 1).await;
    // Two runs at once: deleted, and counted, once.
    let (a, b) = tokio::join!(dishes::delete_emptied(&pool), dishes::delete_emptied(&pool));
    assert_eq!(a.unwrap() + b.unwrap(), 1);
    assert!(matches!(
        dishes::get(&pool, u, empty.id).await,
        Err(Error::NotFound)
    ));
    assert_eq!(dishes::list(&pool, u).await.unwrap().len(), 2);
    assert_eq!(dishes::list(&pool, other).await.unwrap().len(), 1);

    // The meal stays, with its values; deleting it later has no stock to give back to.
    let meals = meals::list_day(&pool, u, day()).await.unwrap();
    let meal = meals.iter().find(|m| m.id == eaten.meal.id).unwrap();
    assert_eq!((meal.kcal, meal.dish_id), (1200.0, None));
    meals::delete(&pool, u, meal.id).await.unwrap();
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn any_restock_cancels_the_deletion(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    dishes::set_cleanup(&pool, u, ON).await.unwrap();
    let patch = |json: &str| serde_json::from_str(json).unwrap();
    for restock in ["stock", "update", "meal"] {
        let d = dishes::create(&pool, u, soup(1.0)).await.unwrap();
        let meal = dishes::eat(&pool, u, eat(d.id, 1.0)).await.unwrap().meal;
        wait_hours(&pool, 40).await;
        // Writes that leave it empty do not restart the delay.
        let before = dishes::get(&pool, u, d.id).await.unwrap().deletes_at;
        assert!(before.is_some());
        let r = dishes::update(&pool, u, d.id, patch(r#"{"name": "Soupe 2"}"#))
            .await
            .unwrap();
        assert_eq!(r.deletes_at, before);
        let r = dishes::adjust_stock(&pool, u, d.id, -1.0).await.unwrap();
        assert_eq!(r.deletes_at, before);

        match restock {
            "stock" => drop(dishes::adjust_stock(&pool, u, d.id, 0.5).await.unwrap()),
            "update" => drop(
                dishes::update(&pool, u, d.id, patch(r#"{"portions_left": 1}"#))
                    .await
                    .unwrap(),
            ),
            _ => meals::delete(&pool, u, meal.id).await.unwrap(),
        }
        let r = dishes::get(&pool, u, d.id).await.unwrap();
        assert_eq!(r.deletes_at, None, "{restock}");
        wait_hours(&pool, 100).await;
        assert_eq!(dishes::delete_emptied(&pool).await.unwrap(), 0, "{restock}");

        // Empty again: 48 hours from now, whichever write empties it.
        let r = if restock == "stock" {
            dishes::adjust_stock(&pool, u, d.id, -1.0).await.unwrap()
        } else {
            dishes::update(&pool, u, d.id, patch(r#"{"portions_left": 0}"#))
                .await
                .unwrap()
        };
        let due = r.deletes_at.unwrap() - chrono::Utc::now();
        assert!(due.num_minutes() >= 47 * 60 + 58, "{restock}");
        dishes::delete(&pool, u, d.id).await.unwrap();
    }
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn the_delay_starts_when_the_cleanup_is_switched_on(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let d = dishes::create(&pool, u, soup(1.0)).await.unwrap();
    dishes::eat(&pool, u, eat(d.id, 1.0)).await.unwrap();
    wait_hours(&pool, 1000).await;
    assert_eq!(dishes::delete_emptied(&pool).await.unwrap(), 0);

    dishes::set_cleanup(&pool, u, ON).await.unwrap();
    assert_eq!(dishes::delete_emptied(&pool).await.unwrap(), 0);
    let due = || async {
        dishes::get(&pool, u, d.id)
            .await
            .unwrap()
            .deletes_at
            .unwrap()
    };
    let left = due().await - chrono::Utc::now();
    assert!((47 * 60 + 58..=48 * 60).contains(&left.num_minutes()));
    wait_hours(&pool, 47).await;
    // On again while it is on: the delay keeps running.
    let before = due().await;
    dishes::set_cleanup(&pool, u, ON).await.unwrap();
    assert_eq!(due().await, before);
    assert_eq!(dishes::delete_emptied(&pool).await.unwrap(), 0);
    let off = dishes::Cleanup { enabled: false };
    assert!(!dishes::set_cleanup(&pool, u, off).await.unwrap().enabled);
    wait_hours(&pool, 1000).await;
    assert_eq!(dishes::delete_emptied(&pool).await.unwrap(), 0);
    dishes::set_cleanup(&pool, u, ON).await.unwrap();
    wait_hours(&pool, 48).await;
    assert_eq!(dishes::delete_emptied(&pool).await.unwrap(), 1);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn a_dish_restocked_during_the_cleanup_is_kept(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    dishes::set_cleanup(&pool, u, ON).await.unwrap();
    let d = dishes::create(&pool, u, soup(1.0)).await.unwrap();
    dishes::eat(&pool, u, eat(d.id, 1.0)).await.unwrap();
    wait_hours(&pool, 49).await;
    // A restock not committed yet: the cleanup waits for the row, then sees the new stock.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("UPDATE dishes SET portions_left = 1, emptied_at = NULL")
        .execute(&mut *tx)
        .await
        .unwrap();
    let job = tokio::spawn({
        let pool = pool.clone();
        async move { dishes::delete_emptied(&pool).await.unwrap() }
    });
    // Until it is really waiting on the lock.
    let mut waiting = false;
    for _ in 0..200 {
        waiting = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock')",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if waiting {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(waiting && !job.is_finished());
    tx.commit().await.unwrap();
    assert_eq!(job.await.unwrap(), 0);
    assert!(dishes::get(&pool, u, d.id).await.is_ok());
}
