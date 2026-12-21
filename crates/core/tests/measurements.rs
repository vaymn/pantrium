//! Body measurements (#186).

use chrono::NaiveDate;
use pantrium_core::measurements::{self, NewMeasurements};
use pantrium_core::{goals, users, Error};
use sqlx::PgPool;

fn d(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

fn input(json: serde_json::Value) -> NewMeasurements {
    serde_json::from_value(json).unwrap()
}

const TODAY: &str = "2026-03-10";

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn same_day_completes_the_entry(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let today = d(TODAY);
    let m = measurements::log(
        &pool,
        u,
        input(serde_json::json!({ "waist": 90.04 })),
        today,
    )
    .await
    .unwrap();
    assert_eq!((m.day, m.waist, m.hips), (today, Some(90.0), None));

    // Hips the same day: one entry with both.
    let m = measurements::log(
        &pool,
        u,
        input(serde_json::json!({ "hips": 101.5, "note": "à jeun" })),
        today,
    )
    .await
    .unwrap();
    assert_eq!(
        (m.waist, m.hips, m.note.as_deref()),
        (Some(90.0), Some(101.5), Some("à jeun"))
    );

    // Waist again: replaces only the waist.
    let m = measurements::log(&pool, u, input(serde_json::json!({ "waist": 89 })), today)
        .await
        .unwrap();
    assert_eq!(
        (m.waist, m.hips, m.note.as_deref()),
        (Some(89.0), Some(101.5), Some("à jeun"))
    );

    // Clearing hips keeps the waist; an empty note clears it.
    let m = measurements::log(
        &pool,
        u,
        input(serde_json::json!({ "hips": null, "note": "" })),
        today,
    )
    .await
    .unwrap();
    assert_eq!((m.waist, m.hips, m.note.clone()), (Some(89.0), None, None));

    let all = measurements::list(&pool, u, today, today).await.unwrap();
    assert_eq!(all, vec![m]);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn invalid_entries_are_refused(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let today = d(TODAY);
    let refused = |r: pantrium_core::Result<measurements::Measurement>| {
        assert!(matches!(r, Err(Error::Validation(_))), "{r:?}")
    };
    refused(measurements::log(&pool, u, input(serde_json::json!({})), today).await);
    refused(
        measurements::log(
            &pool,
            u,
            input(serde_json::json!({ "note": "rien" })),
            today,
        )
        .await,
    );
    refused(measurements::log(&pool, u, input(serde_json::json!({ "waist": null })), today).await);
    refused(measurements::log(&pool, u, input(serde_json::json!({ "waist": 9 })), today).await);
    refused(measurements::log(&pool, u, input(serde_json::json!({ "waist": 301 })), today).await);
    refused(
        measurements::log(
            &pool,
            u,
            input(serde_json::json!({ "day": "2026-03-11", "waist": 90 })),
            today,
        )
        .await,
    );
    assert!(serde_json::from_value::<NewMeasurements>(serde_json::json!({ "belly": 90 })).is_err());
    assert!(measurements::list(&pool, u, today, today)
        .await
        .unwrap()
        .is_empty());

    // Clearing the last measurement is refused and keeps the entry as it was.
    measurements::log(&pool, u, input(serde_json::json!({ "waist": 90 })), today)
        .await
        .unwrap();
    refused(measurements::log(&pool, u, input(serde_json::json!({ "waist": null })), today).await);
    let kept = measurements::list(&pool, u, today, today).await.unwrap();
    assert_eq!(kept[0].waist, Some(90.0));
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn entries_belong_to_their_user(pool: PgPool) {
    let me = users::ensure_user(&pool, "moi").await.unwrap();
    let other = users::ensure_user(&pool, "autre").await.unwrap();
    let today = d(TODAY);
    measurements::log(&pool, me, input(serde_json::json!({ "waist": 90 })), today)
        .await
        .unwrap();

    assert!(measurements::list(&pool, other, today, today)
        .await
        .unwrap()
        .is_empty());
    assert!(matches!(
        measurements::delete(&pool, other, today).await,
        Err(Error::NotFound)
    ));
    // The other user's log creates their own entry, mine is unchanged.
    measurements::log(
        &pool,
        other,
        input(serde_json::json!({ "waist": 70 })),
        today,
    )
    .await
    .unwrap();
    let mine = measurements::list(&pool, me, today, today).await.unwrap();
    assert_eq!(mine[0].waist, Some(90.0));

    measurements::delete(&pool, me, today).await.unwrap();
    assert!(measurements::list(&pool, me, today, today)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        measurements::list(&pool, other, today, today)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn goals_and_weight_are_untouched(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let before = goals::get(&pool, u).await.unwrap();
    measurements::log(
        &pool,
        u,
        input(serde_json::json!({ "waist": 90, "hips": 100 })),
        d(TODAY),
    )
    .await
    .unwrap();
    assert_eq!(goals::get(&pool, u).await.unwrap(), before);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn list_and_changes(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let today = d(TODAY);
    for (day, waist) in [
        ("2026-03-01", 92.0),
        ("2026-03-05", 91.0),
        ("2026-03-09", 90.2),
    ] {
        measurements::log(
            &pool,
            u,
            input(serde_json::json!({ "day": day, "waist": waist })),
            today,
        )
        .await
        .unwrap();
    }
    let l = measurements::list(&pool, u, d("2026-03-02"), today)
        .await
        .unwrap();
    assert_eq!(
        l.iter().map(|m| m.day).collect::<Vec<_>>(),
        [d("2026-03-05"), d("2026-03-09")]
    );
    assert_eq!(measurements::changes(&l)["waist"].change, -0.8);
    assert!(matches!(
        measurements::list(&pool, u, today, d("2026-03-01")).await,
        Err(Error::Validation(_))
    ));
}

/// Body fat (#192): a measurement like the others, in %, 3 to 70; with `auto_adjust` off it changes
/// nothing else.
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn body_fat_is_a_measurement(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let today = d(TODAY);
    // Saved answers with another body fat, so "unchanged" is checked against a real profile.
    let saved: pantrium_core::profile::Answers = serde_json::from_value(serde_json::json!({
        "sex": "male", "birth_year": 1990, "height_cm": 178, "weight_kg": 80, "body": "unknown",
        "body_fat_pct": 18, "work": "seated", "walking": "medium", "logs_sport": true, "aim": "maintain"
    }))
    .unwrap();
    pantrium_core::profile::save_answers(&pool, u, saved, today)
        .await
        .unwrap();
    let answers = pantrium_core::profile::get(&pool, u).await.unwrap().answers;
    assert_eq!(answers.as_ref().unwrap().body_fat_pct, Some(18.0));
    let goals_before = goals::get(&pool, u).await.unwrap();

    // Alone, it makes an entry; the waist the same day completes it.
    let m = measurements::log(
        &pool,
        u,
        input(serde_json::json!({ "body_fat_pct": 21.44 })),
        today,
    )
    .await
    .unwrap();
    assert_eq!((m.body_fat_pct, m.waist), (Some(21.4), None));
    let m = measurements::log(&pool, u, input(serde_json::json!({ "waist": 90 })), today)
        .await
        .unwrap();
    assert_eq!((m.body_fat_pct, m.waist), (Some(21.4), Some(90.0)));

    for bad in [2.0, 71.0] {
        let r = measurements::log(
            &pool,
            u,
            input(serde_json::json!({ "body_fat_pct": bad })),
            today,
        )
        .await;
        assert!(
            matches!(&r, Err(Error::Validation(m)) if m.contains("entre 3 et 70 %")),
            "{r:?}"
        );
    }
    // Clearing it keeps the waist, and the other way round.
    let m = measurements::log(
        &pool,
        u,
        input(serde_json::json!({ "body_fat_pct": null })),
        today,
    )
    .await
    .unwrap();
    assert_eq!((m.body_fat_pct, m.waist), (None, Some(90.0)));
    measurements::log(
        &pool,
        u,
        input(serde_json::json!({ "body_fat_pct": 22 })),
        today,
    )
    .await
    .unwrap();
    let m = measurements::log(&pool, u, input(serde_json::json!({ "waist": null })), today)
        .await
        .unwrap();
    assert_eq!((m.body_fat_pct, m.waist), (Some(22.0), None));

    let earlier = measurements::log(
        &pool,
        u,
        input(serde_json::json!({ "day": "2026-03-01", "body_fat_pct": 23.2 })),
        today,
    )
    .await
    .unwrap();
    let all = measurements::list(&pool, u, earlier.day, today)
        .await
        .unwrap();
    assert_eq!(measurements::changes(&all)["body_fat_pct"].change, -1.2);

    // With auto_adjust off (the default): neither the goals nor the questionnaire's answers change.
    assert_eq!(goals::get(&pool, u).await.unwrap(), goals_before);
    assert_eq!(
        pantrium_core::profile::get(&pool, u).await.unwrap().answers,
        answers
    );
}

/// Body fat trend (#193): the mean of the last 28 days, from 2 readings.
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn body_fat_trend_needs_two_recent_readings(pool: PgPool) {
    let u = users::ensure_user(&pool, "moi").await.unwrap();
    let today = d(TODAY);
    let log = |day: &'static str, fat: f64| {
        let pool = pool.clone();
        async move {
            measurements::log(
                &pool,
                u,
                input(serde_json::json!({ "day": day, "body_fat_pct": fat })),
                d(TODAY),
            )
            .await
            .unwrap();
        }
    };
    // Too old (29 days before), then a single recent one: no trend.
    log("2026-02-09", 30.0).await;
    log("2026-03-01", 22.0).await;
    measurements::log(&pool, u, input(serde_json::json!({ "waist": 90 })), today)
        .await
        .unwrap();
    assert_eq!(
        measurements::body_fat_trend(&pool, u, today).await.unwrap(),
        None
    );
    log("2026-03-10", 21.5).await;
    assert_eq!(
        measurements::body_fat_trend(&pool, u, today).await.unwrap(),
        Some(21.8)
    );
    // 27 days before is still in the window.
    log("2026-02-11", 24.4).await;
    assert_eq!(
        measurements::body_fat_trend(&pool, u, today).await.unwrap(),
        Some(22.6)
    );
    // Another user's readings never count.
    let other = users::ensure_user(&pool, "autre").await.unwrap();
    assert_eq!(
        measurements::body_fat_trend(&pool, other, today)
            .await
            .unwrap(),
        None
    );
}
