//! Integration tests against PostgreSQL. `#[sqlx::test]` creates a fresh database per test
//! (needs DATABASE_URL pointing to a server where the user can create databases).

use chrono::NaiveDate;
use pantrium_core::{activities, goals, meals, model::Slot, summary, users, weights, Error};
use sqlx::PgPool;

fn d(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

fn meal(day: &str, slot: Slot, kcal: f64, p: f64, c: f64, f: f64) -> meals::NewMeal {
    meals::NewMeal {
        day: d(day),
        slot,
        name: "Repas".into(),
        description: String::new(),
        kcal,
        protein: p,
        carbs: c,
        fat: f,
        note: None,
    }
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn ensure_user_is_idempotent_and_creates_goals(pool: PgPool) {
    let a = users::ensure_user(&pool, "moi").await.unwrap();
    let b = users::ensure_user(&pool, "moi").await.unwrap();
    assert_eq!(a, b);
    assert_eq!(goals::get(&pool, a).await.unwrap().kcal, 2200.0);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn meal_crud_and_validation(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let mut m = meal("2026-11-28", Slot::Lunch, 612.4, 40.04, 60.0, 20.0);
    m.note = Some("  portion de 350 g ".into());
    let created = meals::create(&pool, u, m).await.unwrap();
    assert_eq!(created.kcal, 612.0);
    assert_eq!(created.protein, 40.0);
    assert_eq!(created.note.as_deref(), Some("portion de 350 g"));

    let patch = meals::MealPatch {
        kcal: Some(500.0),
        note: Some(Some(String::new())),
        ..Default::default()
    };
    let updated = meals::update(&pool, u, created.id, patch).await.unwrap();
    assert_eq!(
        (updated.kcal, updated.carbs, updated.note),
        (500.0, 60.0, None)
    );

    let bad = meals::update(
        &pool,
        u,
        created.id,
        meals::MealPatch {
            fat: Some(-1.0),
            ..Default::default()
        },
    )
    .await;
    assert!(matches!(bad, Err(Error::Validation(_))));
    let mut empty = meal("2026-11-28", Slot::Lunch, 1.0, 0.0, 0.0, 0.0);
    empty.name = "  ".into();
    assert!(matches!(
        meals::create(&pool, u, empty).await,
        Err(Error::Validation(_))
    ));

    meals::delete(&pool, u, created.id).await.unwrap();
    assert!(matches!(
        meals::delete(&pool, u, created.id).await,
        Err(Error::NotFound)
    ));
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn data_is_scoped_per_user(pool: PgPool) {
    let a = users::ensure_user(&pool, "a").await.unwrap();
    let b = users::ensure_user(&pool, "b").await.unwrap();
    let m = meals::create(
        &pool,
        a,
        meal("2026-11-28", Slot::Dinner, 700.0, 30.0, 80.0, 25.0),
    )
    .await
    .unwrap();
    assert!(matches!(
        meals::get(&pool, b, m.id).await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        meals::delete(&pool, b, m.id).await,
        Err(Error::NotFound)
    ));
    assert!(meals::list_day(&pool, b, d("2026-11-28"))
        .await
        .unwrap()
        .is_empty());
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn day_summary_applies_activity_bonus(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    meals::create(
        &pool,
        u,
        meal("2026-11-28", Slot::Breakfast, 500.0, 20.0, 70.0, 15.0),
    )
    .await
    .unwrap();
    meals::create(
        &pool,
        u,
        meal("2026-11-28", Slot::Dinner, 900.0, 50.0, 90.0, 35.0),
    )
    .await
    .unwrap();
    meals::create(
        &pool,
        u,
        meal("2026-11-27", Slot::Dinner, 1000.0, 0.0, 0.0, 0.0),
    )
    .await
    .unwrap();
    let act = activities::NewActivity {
        day: d("2026-11-28"),
        name: "Vélo".into(),
        minutes: Some(45.0),
        kcal: 300.0,
        note: None,
    };
    activities::create(&pool, u, act).await.unwrap();

    let s = summary::day(&pool, u, d("2026-11-28"), d("2026-11-28"))
        .await
        .unwrap();
    assert_eq!(s.totals.kcal, 1400.0);
    assert_eq!(s.bonus.kcal, 150.0);
    assert_eq!(s.goals.kcal, 2350.0);
    assert_eq!(s.remaining_kcal, 950.0);
    assert_eq!(s.slots.len(), 2);

    let r = summary::range(&pool, u, d("2026-11-26"), d("2026-11-28"))
        .await
        .unwrap();
    let kcal: Vec<f64> = r.iter().map(|t| t.kcal).collect();
    assert_eq!(kcal, vec![0.0, 1000.0, 1400.0]);
    assert_eq!(r[2].goal_kcal, 2350.0);
    assert_eq!((r[0].activity_count, r[2].activity_count), (0, 1));
    assert_eq!(
        (r[2].goal_carbs, r[2].goal_protein, r[0].goal_carbs),
        (270.0, 140.0, 240.0)
    );
    assert!(summary::range(&pool, u, d("2026-11-28"), d("2026-11-26"))
        .await
        .is_err());
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn goals_partial_update(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let g = goals::update(
        &pool,
        u,
        goals::GoalsPatch {
            kcal: Some(2000.0),
            weight_kg: Some(Some(72.5)),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        (g.kcal, g.protein, g.weight_kg),
        (2000.0, 140.0, Some(72.5))
    );
    assert_eq!(goals::get(&pool, u).await.unwrap(), g);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn null_clears_optional_fields(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let act = activities::NewActivity {
        day: d("2026-11-28"),
        name: "Vélo".into(),
        minutes: Some(45.0),
        kcal: 300.0,
        note: None,
    };
    let a = activities::create(&pool, u, act).await.unwrap();

    let keep: activities::ActivityPatch = serde_json::from_str(r#"{"kcal": 250}"#).unwrap();
    assert_eq!(
        activities::update(&pool, u, a.id, keep)
            .await
            .unwrap()
            .minutes,
        Some(45.0)
    );
    let clear: activities::ActivityPatch = serde_json::from_str(r#"{"minutes": null}"#).unwrap();
    assert_eq!(
        activities::update(&pool, u, a.id, clear)
            .await
            .unwrap()
            .minutes,
        None
    );

    goals::update(
        &pool,
        u,
        serde_json::from_str(r#"{"weight_kg": 70}"#).unwrap(),
    )
    .await
    .unwrap();
    let g = goals::update(
        &pool,
        u,
        serde_json::from_str(r#"{"weight_kg": null}"#).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(g.weight_kg, None);

    assert!(serde_json::from_str::<meals::MealPatch>(r#"{"kcals": 1}"#).is_err());
    // null is only accepted where it means "clear".
    assert!(serde_json::from_str::<meals::MealPatch>(r#"{"kcal": null}"#).is_err());
    assert!(serde_json::from_str::<meals::MealPatch>(r#"{"name": null}"#).is_err());
    let m = meals::create(
        &pool,
        u,
        meal("2026-11-28", Slot::Lunch, 100.0, 1.0, 1.0, 1.0),
    )
    .await
    .unwrap();
    meals::update(
        &pool,
        u,
        m.id,
        serde_json::from_str(r#"{"note": "bol"}"#).unwrap(),
    )
    .await
    .unwrap();
    let m = meals::update(
        &pool,
        u,
        m.id,
        serde_json::from_str(r#"{"note": null}"#).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(m.note, None);
}

/// Two edits of different fields of the same row at the same time: both are kept (#165).
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn concurrent_edits_are_not_lost(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let m = meals::create(
        &pool,
        u,
        meal("2026-11-28", Slot::Lunch, 400.0, 20.0, 50.0, 10.0),
    )
    .await
    .unwrap();
    for round in 0..20 {
        let kcal = 500.0 + round as f64;
        let (a, b) = tokio::join!(
            meals::update(
                &pool,
                u,
                m.id,
                meals::MealPatch {
                    kcal: Some(kcal),
                    ..Default::default()
                },
            ),
            meals::update(
                &pool,
                u,
                m.id,
                meals::MealPatch {
                    name: Some(format!("Repas {round}")),
                    ..Default::default()
                },
            ),
        );
        a.unwrap();
        b.unwrap();
        let now = meals::get(&pool, u, m.id).await.unwrap();
        assert_eq!((now.kcal, now.name), (kcal, format!("Repas {round}")));

        // Goals edited while a weigh-in moves the goal weight.
        let kg = 70.0 + round as f64 / 10.0;
        let (g, w) = tokio::join!(
            goals::update(
                &pool,
                u,
                goals::GoalsPatch {
                    kcal: Some(2000.0 + round as f64),
                    ..Default::default()
                },
            ),
            weights::log(
                &pool,
                u,
                d("2026-11-28"),
                weights::NewWeight {
                    day: None,
                    kg,
                    note: None,
                },
            ),
        );
        g.unwrap();
        w.unwrap();
        let g = goals::get(&pool, u).await.unwrap();
        assert_eq!((g.kcal, g.weight_kg), (2000.0 + round as f64, Some(kg)));
    }
}

/// Upper bounds (#166): just below is accepted, just above refused.
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn amounts_have_upper_bounds(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let invalid = |r: Result<_, Error>| matches!(r, Err(Error::Validation(_)));

    meals::create(
        &pool,
        u,
        meal("2026-11-28", Slot::Lunch, 20_000.0, 2_000.0, 0.0, 0.0),
    )
    .await
    .unwrap();
    assert!(invalid(
        meals::create(
            &pool,
            u,
            meal("2026-11-28", Slot::Lunch, 20_001.0, 0.0, 0.0, 0.0)
        )
        .await
        .map(|_| ())
    ));
    assert!(invalid(
        meals::create(
            &pool,
            u,
            meal("2026-11-28", Slot::Lunch, 1e300, 0.0, 0.0, 0.0)
        )
        .await
        .map(|_| ())
    ));
    assert!(invalid(
        meals::create(
            &pool,
            u,
            meal("2026-11-28", Slot::Lunch, 1.0, 0.0, 0.0, 2_001.0)
        )
        .await
        .map(|_| ())
    ));

    let m = meals::create(
        &pool,
        u,
        meal("2026-11-28", Slot::Lunch, 1.0, 0.0, 0.0, 0.0),
    )
    .await
    .unwrap();
    let mp = |kcal, fat| meals::MealPatch {
        kcal,
        fat,
        ..Default::default()
    };
    meals::update(&pool, u, m.id, mp(Some(20_000.0), Some(2_000.0)))
        .await
        .unwrap();
    for bad in [mp(Some(20_001.0), None), mp(None, Some(2_001.0))] {
        assert!(invalid(
            meals::update(&pool, u, m.id, bad).await.map(|_| ())
        ));
    }

    let act = |minutes: f64, kcal: f64| activities::NewActivity {
        day: d("2026-11-28"),
        name: "Vélo".into(),
        minutes: Some(minutes),
        kcal,
        note: None,
    };
    activities::create(&pool, u, act(1440.0, 10_000.0))
        .await
        .unwrap();
    assert!(invalid(
        activities::create(&pool, u, act(1441.0, 1.0))
            .await
            .map(|_| ())
    ));
    assert!(invalid(
        activities::create(&pool, u, act(1.0, 10_001.0))
            .await
            .map(|_| ())
    ));

    let goal = |kcal: Option<f64>, fat: Option<f64>, w: Option<Option<f64>>| goals::GoalsPatch {
        kcal,
        fat,
        weight_kg: w,
        ..Default::default()
    };
    for ok in [
        goal(Some(800.0), None, None),
        goal(Some(10_000.0), Some(1_000.0), Some(Some(30.0))),
        goal(None, None, Some(Some(300.0))),
        goal(None, None, Some(None)),
    ] {
        goals::update(&pool, u, ok).await.unwrap();
    }
    for bad in [
        goal(Some(799.0), None, None),
        goal(Some(10_001.0), None, None),
        goal(None, Some(1_001.0), None),
        goal(None, None, Some(Some(0.0))),
        goal(None, None, Some(Some(301.0))),
    ] {
        assert!(invalid(goals::update(&pool, u, bad).await.map(|_| ())));
    }
}
