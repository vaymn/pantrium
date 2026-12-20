//! Goals applied automatically from the trends (#194).

use chrono::{Duration, NaiveDate};
use pantrium_core::{goals, profile, summary, users, weights, Error};
use sqlx::PgPool;
use uuid::Uuid;

fn d(s: &str) -> NaiveDate {
    s.parse().unwrap()
}
const TODAY: &str = "2026-03-10";

/// A user whose saved answers say 95 kg, with the goals they give, weighing 80 kg today.
async fn setup(pool: &PgPool, name: &str) -> (Uuid, goals::Goals) {
    let u = users::ensure_user(pool, name).await.unwrap();
    let answers: profile::Answers = serde_json::from_value(serde_json::json!({
        "sex": "male", "birth_year": 1990, "height_cm": 178, "weight_kg": 95, "body": "unknown",
        "work": "seated", "walking": "medium", "logs_sport": true, "aim": "maintain"
    }))
    .unwrap();
    let e = profile::estimate(&answers, d(TODAY)).unwrap();
    let g = profile::apply(
        pool,
        u,
        profile::Apply {
            answers,
            kcal: e.kcal,
            protein: e.protein,
            carbs: e.carbs,
            fat: e.fat,
        },
        d(TODAY),
    )
    .await
    .unwrap();
    weigh(pool, u, TODAY, 80.0).await;
    (u, g)
}

async fn weigh(pool: &PgPool, u: Uuid, day: &str, kg: f64) {
    let w = weights::NewWeight {
        day: Some(d(day)),
        kg,
        note: None,
    };
    weights::log(pool, u, d(day), w).await.unwrap();
}

async fn turn_on(pool: &PgPool, u: Uuid) {
    let p: goals::GoalsPatch =
        serde_json::from_value(serde_json::json!({ "auto_adjust": true })).unwrap();
    assert!(goals::update(pool, u, p).await.unwrap().auto_adjust);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn off_by_default_nothing_changes(pool: PgPool) {
    let (u, before) = setup(&pool, "moi").await;
    assert!(!before.auto_adjust);
    assert_eq!(goals::auto::run(&pool, u, d(TODAY)).await.unwrap(), None);
    // The update is there, only proposed.
    let e = goals::expenditure::load(&pool, u, d(TODAY)).await.unwrap();
    assert!(e.update.is_some());
    assert_eq!(goals::get(&pool, u).await.unwrap().kcal, before.kcal);
    assert!(goals::auto::list(&pool, u).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn applied_at_most_once_every_7_days(pool: PgPool) {
    let (u, before) = setup(&pool, "moi").await;
    turn_on(&pool, u).await;
    let update = goals::expenditure::load(&pool, u, d(TODAY))
        .await
        .unwrap()
        .update
        .unwrap();
    let a = goals::auto::run(&pool, u, d(TODAY))
        .await
        .unwrap()
        .expect("adjusted");
    assert_eq!(a.goals_before.0.kcal, before.kcal);
    assert_eq!(a.goals_after.0.kcal, update.estimate.kcal);
    assert_eq!(a.weight_kg, Some(80.0));
    let g = goals::get(&pool, u).await.unwrap();
    assert_eq!(g.kcal, update.estimate.kcal);
    assert!(g.auto_adjust, "the setting stays on");
    let answers = profile::get(&pool, u).await.unwrap().answers.unwrap();
    assert_eq!(answers.weight_kg, 80.0);
    // Told until seen.
    assert_eq!(
        goals::auto::pending(&pool, u, d(TODAY))
            .await
            .unwrap()
            .map(|p| p.id),
        Some(a.id)
    );

    // 6 days later, a new trend: too soon. The weigh-in itself runs the adjustment.
    weigh(&pool, u, "2026-03-16", 70.0).await;
    weigh(&pool, u, "2026-03-16", 70.0).await;
    assert_eq!(goals::auto::list(&pool, u).await.unwrap().len(), 1);
    // 7 days later: applied again, by the weigh-in.
    weigh(&pool, u, "2026-03-17", 70.0).await;
    let all = goals::auto::list(&pool, u).await.unwrap();
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(all[0].day, d("2026-03-17"));
    assert!(all[0].goals_after.0.kcal < all[0].goals_before.0.kcal);
}

/// The 7-day rule is checked again under the goals lock: a `run` that passed the first check
/// while another adjustment was being written applies nothing.
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn the_rule_is_checked_again_under_the_lock(pool: PgPool) {
    let (u, _) = setup(&pool, "moi").await;
    turn_on(&pool, u).await;
    let today = d(TODAY);
    // Hold the lock, start a run (it passes the unlocked check and waits for the lock).
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM goals WHERE user_id = $1 FOR UPDATE")
        .bind(u)
        .execute(&mut *tx)
        .await
        .unwrap();
    let waiting = tokio::spawn({
        let pool = pool.clone();
        async move { goals::auto::run(&pool, u, today).await }
    });
    // Wait until it is blocked on the lock.
    for _ in 0..100 {
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM pg_stat_activity WHERE wait_event_type = 'Lock' AND datname = current_database()",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if n > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    // Meanwhile, an adjustment of today is written.
    sqlx::query(
        "INSERT INTO goal_adjustments (user_id, day, goals_before, goals_after, sport_in_goal_before)
         VALUES ($1, $2, $3, $3, false)",
    )
    .bind(u)
    .bind(today)
    .bind(serde_json::json!({ "kcal": 2000, "protein": 100, "carbs": 250, "fat": 70 }))
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(waiting.await.unwrap().unwrap(), None);
    assert_eq!(goals::auto::list(&pool, u).await.unwrap().len(), 1);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn two_reads_at_once_apply_once(pool: PgPool) {
    let (u, _) = setup(&pool, "moi").await;
    turn_on(&pool, u).await;
    let today = d(TODAY);
    let (a, b) = tokio::join!(
        goals::auto::run(&pool, u, today),
        goals::auto::run(&pool, u, today)
    );
    let made = [a.unwrap(), b.unwrap()].into_iter().flatten().count();
    assert_eq!(made, 1);
    assert_eq!(goals::auto::list(&pool, u).await.unwrap().len(), 1);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn undo_puts_back_goals_and_answers(pool: PgPool) {
    let (u, before) = setup(&pool, "moi").await;
    turn_on(&pool, u).await;
    let today = d(TODAY);
    let a = goals::auto::run(&pool, u, today).await.unwrap().unwrap();

    // Another user can neither undo nor acknowledge it.
    let (other, _) = setup(&pool, "autre").await;
    assert!(matches!(
        goals::auto::undo(&pool, other, a.id, today).await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        goals::auto::seen(&pool, other, a.id).await,
        Err(Error::NotFound)
    ));

    // The flag of before is put back exactly, even if it changed since (set here by hand).
    sqlx::query("UPDATE goals SET sport_in_goal = true WHERE user_id = $1")
        .bind(u)
        .execute(&pool)
        .await
        .unwrap();
    let g = goals::auto::undo(&pool, u, a.id, today).await.unwrap();
    assert_eq!(g.sport_in_goal, before.sport_in_goal);
    assert_eq!(
        (g.kcal, g.protein, g.carbs, g.fat),
        (before.kcal, before.protein, before.carbs, before.fat)
    );
    // The goals' weight still follows the weigh-ins.
    assert_eq!(g.weight_kg, Some(80.0));
    assert_eq!(
        profile::get(&pool, u)
            .await
            .unwrap()
            .answers
            .unwrap()
            .weight_kg,
        95.0
    );
    assert!(matches!(
        goals::auto::undo(&pool, u, a.id, today).await,
        Err(Error::Validation(_))
    ));
    assert_eq!(goals::auto::pending(&pool, u, today).await.unwrap(), None);
    // Undoing waits 7 more days: not applied again 6 days later.
    assert_eq!(
        goals::auto::run(&pool, u, today + Duration::days(6))
            .await
            .unwrap(),
        None
    );
    assert!(goals::auto::run(&pool, u, today + Duration::days(7))
        .await
        .unwrap()
        .is_some());
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn undo_never_overwrites_a_later_change(pool: PgPool) {
    let (u, _) = setup(&pool, "moi").await;
    turn_on(&pool, u).await;
    let a = goals::auto::run(&pool, u, d(TODAY)).await.unwrap().unwrap();
    let p: goals::GoalsPatch = serde_json::from_value(serde_json::json!({ "kcal": 2000 })).unwrap();
    goals::update(&pool, u, p).await.unwrap();
    assert!(matches!(
        goals::auto::undo(&pool, u, a.id, d(TODAY)).await,
        Err(Error::Validation(_))
    ));
    assert_eq!(goals::get(&pool, u).await.unwrap().kcal, 2000.0);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn seen_and_day_summary(pool: PgPool) {
    let (u, _) = setup(&pool, "moi").await;
    turn_on(&pool, u).await;
    let today = d(TODAY);
    // Reading the day applies it and tells it.
    let s = summary::day(&pool, u, today, today).await.unwrap();
    let a = s.goals_adjusted.expect("told");
    assert_eq!(s.base_goals.kcal, a.goals_after.0.kcal);
    goals::auto::seen(&pool, u, a.id).await.unwrap();
    assert!(summary::day(&pool, u, today, today)
        .await
        .unwrap()
        .goals_adjusted
        .is_none());
}
