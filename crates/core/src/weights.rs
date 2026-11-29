//! Weigh-ins and the expenditure they reveal (#124).
//!
//! - one weigh-in per day (the last one replaces it); the day's weight varies by ±1 kg with
//!   water, so what counts is the **trend**: the mean of the weigh-ins of the last 7 days;
//! - after at least 14 days between the first and last weigh-in, with meals logged on most days,
//!   the **observed expenditure** = average intake − weight change × 7 700 kcal/kg, the weight
//!   change being the least-squares slope of the weigh-ins (less noisy than two end points);
//! - compared with the questionnaire's estimate (#119), it may **propose** a new personal
//!   adjustment, one 5 % step at a time (smoothed), never applied without the user's agreement.

use chrono::NaiveDate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{Error, Result};
use crate::model::clean_note;
use crate::profile::{self, KCAL_PER_KG};
use crate::{goals, summary};

#[derive(Debug, Clone, Serialize, sqlx::FromRow, PartialEq)]
pub struct Weight {
    pub day: NaiveDate,
    /// Body weight, in kg.
    pub kg: f64,
    pub note: Option<String>,
}

/// A weigh-in with the 7-day trend at that day.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct WeightPoint {
    pub day: NaiveDate,
    pub kg: f64,
    pub note: Option<String>,
    /// Mean of the weigh-ins of the 7 days ending that day, in kg.
    pub trend: f64,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewWeight {
    /// Day of the weigh-in, YYYY-MM-DD; defaults to today. A second weigh-in the same day replaces it.
    #[serde(default)]
    pub day: Option<NaiveDate>,
    /// Body weight, in kg.
    pub kg: f64,
    /// e.g. "le matin à jeun".
    #[serde(default)]
    pub note: Option<String>,
}

pub const TREND_DAYS: i64 = 7;
/// Days between the first and the last weigh-in before an observed expenditure is given.
pub const MIN_SPAN_DAYS: i64 = 14;
/// The window looked at for the observed expenditure.
pub const WINDOW_DAYS: i64 = 28;
const MIN_WEIGH_INS: usize = 4;
/// Share of the days of the span with meals logged.
const MIN_LOGGED_SHARE: f64 = 0.7;
/// Gap (kcal/day) between observed and estimated beyond which an adjustment is proposed.
pub const PROPOSE_GAP_KCAL: f64 = 100.0;
/// Trend change (kg) since the questionnaire beyond which a recalculation is suggested.
pub const RECALC_KG: f64 = 2.0;

fn check_kg(kg: f64) -> Result<f64> {
    // Same range as the questionnaire (the goals' weight follows the trend).
    if kg.is_finite() && (30.0..=300.0).contains(&kg) {
        Ok((kg * 10.0).round() / 10.0)
    } else {
        Err(Error::Validation("poids : entre 30 et 300 kg".into()))
    }
}

/// 7-day trend of each weigh-in (`ws` sorted by day).
pub fn trend(ws: &[Weight]) -> Vec<WeightPoint> {
    ws.iter()
        .map(|w| {
            let recent: Vec<f64> = ws
                .iter()
                .filter(|o| o.day <= w.day && (w.day - o.day).num_days() < TREND_DAYS)
                .map(|o| o.kg)
                .collect();
            WeightPoint {
                day: w.day,
                kg: w.kg,
                note: w.note.clone(),
                trend: (recent.iter().sum::<f64>() / recent.len() as f64 * 10.0).round() / 10.0,
            }
        })
        .collect()
}

/// Least-squares slope of the weigh-ins, in kg per day (`None` under two distinct days).
pub fn slope(ws: &[Weight]) -> Option<f64> {
    let first = ws.first()?.day;
    let pts: Vec<(f64, f64)> = ws
        .iter()
        .map(|w| ((w.day - first).num_days() as f64, w.kg))
        .collect();
    let n = pts.len() as f64;
    let mx = pts.iter().map(|p| p.0).sum::<f64>() / n;
    let my = pts.iter().map(|p| p.1).sum::<f64>() / n;
    let sxx: f64 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
    (sxx > 0.0).then(|| pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>() / sxx)
}

pub async fn log(pool: &PgPool, user: Uuid, day: NaiveDate, w: NewWeight) -> Result<Weight> {
    let kg = check_kg(w.kg)?;
    // `day` is today: no weigh-in in the future (it would become the latest trend).
    let today = day;
    let day = w.day.unwrap_or(today);
    if day > today {
        return Err(Error::Validation("pas de pesée dans le futur".into()));
    }
    let saved: Weight = sqlx::query_as(
        "INSERT INTO weights (user_id, day, kg, note) VALUES ($1, $2, $3, $4)
         ON CONFLICT (user_id, day) DO UPDATE SET kg = $3, note = $4
         RETURNING day, kg, note",
    )
    .bind(user)
    .bind(day)
    .bind(kg)
    .bind(clean_note(w.note))
    .fetch_one(pool)
    .await?;
    sync_goal_weight(pool, user).await?;
    Ok(saved)
}

pub async fn delete(pool: &PgPool, user: Uuid, day: NaiveDate) -> Result<()> {
    let r = sqlx::query("DELETE FROM weights WHERE user_id = $1 AND day = $2")
        .bind(user)
        .bind(day)
        .execute(pool)
        .await?;
    if r.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    sync_goal_weight(pool, user).await
}

async fn between(pool: &PgPool, user: Uuid, from: NaiveDate, to: NaiveDate) -> Result<Vec<Weight>> {
    Ok(sqlx::query_as(
        "SELECT day, kg, note FROM weights WHERE user_id = $1 AND day BETWEEN $2 AND $3 ORDER BY day",
    )
    .bind(user)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?)
}

/// Weigh-ins between two days with their trend (computed from the week before `from` too).
pub async fn list(
    pool: &PgPool,
    user: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<WeightPoint>> {
    if to < from {
        return Err(Error::Validation("`to` must not be before `from`".into()));
    }
    let ws = between(
        pool,
        user,
        from - chrono::Duration::days(TREND_DAYS - 1),
        to,
    )
    .await?;
    Ok(trend(&ws).into_iter().filter(|p| p.day >= from).collect())
}

/// The latest trend, used as the body weight of the goals (activity estimates, questionnaire).
async fn latest_trend(pool: &PgPool, user: Uuid) -> Result<Option<WeightPoint>> {
    let (last,): (Option<NaiveDate>,) =
        sqlx::query_as("SELECT max(day) FROM weights WHERE user_id = $1")
            .bind(user)
            .fetch_one(pool)
            .await?;
    let Some(day) = last else { return Ok(None) };
    Ok(list(pool, user, day, day).await?.pop())
}

async fn sync_goal_weight(pool: &PgPool, user: Uuid) -> Result<()> {
    if let Some(t) = latest_trend(pool, user).await? {
        sqlx::query("UPDATE goals SET weight_kg = $2 WHERE user_id = $1")
            .bind(user)
            .bind(t.trend)
            .execute(pool)
            .await?;
    }
    Ok(())
}

/// A new personal adjustment proposed from the observed expenditure, with the goals it gives.
#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq)]
pub struct Proposal {
    /// Personal adjustment to apply, in % (one 5 % step from the current one).
    pub adjust_pct: i32,
    /// The answers to save: the current ones with that adjustment and the trend weight.
    pub answers: profile::Answers,
    /// The questionnaire's result for these answers (the goals to save).
    pub estimate: profile::Estimate,
}

#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq)]
pub struct Expenditure {
    /// Enough data for an observed expenditure.
    pub ready: bool,
    /// What is still missing, in French (when not ready).
    pub missing: Option<String>,
    /// First and last weigh-in used.
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub weigh_ins: usize,
    /// Days with meals logged between `from` and `to`.
    pub logged_days: usize,
    pub span_days: i64,
    /// Average intake on logged days, in kcal.
    pub intake: Option<f64>,
    /// Weight change, in kg per week (negative = loss).
    pub slope_kg_week: Option<f64>,
    /// Observed expenditure: intake − change × 7 700, in kcal/day.
    pub observed: Option<f64>,
    /// Average kcal of the logged activities on logged days. Counted in the expected expenditure
    /// when the usual sport is not already in the goal.
    pub sport: f64,
    /// Expected expenditure: the questionnaire's maintenance (trend weight) + logged sport.
    pub expected: Option<f64>,
    /// observed − expected, in kcal/day.
    pub gap: Option<f64>,
    /// Latest trend, in kg.
    pub trend_kg: Option<f64>,
    /// Weight given in the questionnaire, in kg.
    pub profile_weight_kg: Option<f64>,
    /// The trend moved by 2 kg or more since the questionnaire: redo or recompute it.
    pub recalc_suggested: bool,
    pub proposal: Option<Proposal>,
}

/// Observed vs estimated expenditure over the last 28 days, and a proposal if they differ.
pub async fn expenditure(pool: &PgPool, user: Uuid, today: NaiveDate) -> Result<Expenditure> {
    let start = today - chrono::Duration::days(WINDOW_DAYS - 1);
    let ws = between(pool, user, start, today).await?;
    let latest = latest_trend(pool, user).await?;
    let answers = profile::get(pool, user).await?.answers;
    let trend_kg = latest.map(|t| t.trend);
    let profile_weight_kg = answers.as_ref().map(|a| a.weight_kg);
    let recalc_suggested =
        matches!((trend_kg, profile_weight_kg), (Some(t), Some(p)) if (t - p).abs() >= RECALC_KG);

    let mut e = Expenditure {
        ready: false,
        missing: None,
        from: ws.first().map(|w| w.day),
        to: ws.last().map(|w| w.day),
        weigh_ins: ws.len(),
        logged_days: 0,
        span_days: 0,
        intake: None,
        slope_kg_week: None,
        observed: None,
        sport: 0.0,
        expected: None,
        gap: None,
        trend_kg,
        profile_weight_kg,
        recalc_suggested,
        proposal: None,
    };
    let (Some(from), Some(to)) = (e.from, e.to) else {
        e.missing = Some(format!("Pèse-toi régulièrement : il faut au moins {MIN_SPAN_DAYS} jours entre la première et la dernière pesée."));
        return Ok(e);
    };
    e.span_days = (to - from).num_days();
    let days = summary::range(pool, user, from, to).await?;
    let sport_in_goal = goals::get(pool, user).await?.sport_in_goal;
    let logged: Vec<_> = days.iter().filter(|d| d.kcal > 0.0).collect();
    e.logged_days = logged.len();
    let needed_logged = ((e.span_days + 1) as f64 * MIN_LOGGED_SHARE).ceil() as usize;
    e.missing = if e.span_days < MIN_SPAN_DAYS {
        Some(format!(
            "Encore {} jours de pesées : il en faut {MIN_SPAN_DAYS} entre la première et la dernière.",
            MIN_SPAN_DAYS - e.span_days
        ))
    } else if ws.len() < MIN_WEIGH_INS {
        Some(format!("Au moins {MIN_WEIGH_INS} pesées sont nécessaires."))
    } else if e.logged_days < needed_logged {
        Some(format!(
            "Repas notés {} jour{} sur {} : il en faut au moins {needed_logged} (les jours sans repas ne comptent pas).",
            e.logged_days,
            if e.logged_days > 1 { "s" } else { "" },
            e.span_days + 1
        ))
    } else {
        None
    };
    if e.missing.is_some() {
        return Ok(e);
    }
    e.ready = true;
    let intake = logged.iter().map(|d| d.kcal).sum::<f64>() / logged.len() as f64;
    let slope = slope(&ws).unwrap_or(0.0);
    let observed = intake - slope * KCAL_PER_KG;
    // Logged sessions spend their whole (estimated) kcal; the questionnaire's maintenance leaves
    // sport out unless the user's usual sport is in the goal.
    e.sport = (logged.iter().map(|d| d.burned).sum::<f64>() / logged.len() as f64).round();
    e.intake = Some(intake.round());
    e.slope_kg_week = Some((slope * 7.0 * 100.0).round() / 100.0);
    e.observed = Some(observed.round());

    let Some(answers) = answers else { return Ok(e) };
    let mut current = answers.clone();
    if let Some(t) = trend_kg {
        current.weight_kg = t;
    }
    // Answers the questionnaire would now refuse (e.g. a weight out of its range): the observed
    // expenditure stays, without comparison.
    let Ok(est) = profile::estimate(&current, today) else {
        return Ok(e);
    };
    let expected = est.maintenance + if sport_in_goal { 0.0 } else { e.sport };
    let gap = observed - expected;
    e.expected = Some(expected.round());
    e.gap = Some(gap.round());
    // One 5 % step of the personal adjustment, within −20 … +20 %, when the gap is worth it:
    // over 100 kcal/day and over half a step (so a step does not overshoot).
    let unadjusted = est.maintenance / (1.0 + current.adjust_pct as f64 / 100.0);
    if gap.abs() > PROPOSE_GAP_KCAL.max(0.05 * unadjusted / 2.0) {
        let adjust = (current.adjust_pct + if gap > 0.0 { 5 } else { -5 }).clamp(-20, 20);
        if adjust != current.adjust_pct {
            let answers = profile::Answers {
                adjust_pct: adjust,
                ..current
            };
            if let Ok(estimate) = profile::estimate(&answers, today) {
                e.proposal = Some(Proposal {
                    adjust_pct: adjust,
                    answers,
                    estimate,
                });
            }
        }
    }
    Ok(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(n: i64) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 1, 1).unwrap() + chrono::Duration::days(n)
    }
    fn w(n: i64, kg: f64) -> Weight {
        Weight {
            day: d(n),
            kg,
            note: None,
        }
    }

    #[test]
    fn trend_is_the_mean_of_the_last_seven_days() {
        let t = trend(&[w(0, 80.0), w(3, 81.0), w(6, 79.0), w(7, 78.0)]);
        assert_eq!(t[0].trend, 80.0);
        assert_eq!(t[2].trend, 80.0); // 80, 81, 79
        assert_eq!(t[3].trend, 79.3); // day 0 is out: 81, 79, 78
    }

    #[test]
    fn slope_of_a_steady_loss() {
        // −0.5 kg per week, with ±0.3 kg of water noise.
        let ws: Vec<Weight> = (0..21)
            .map(|n| {
                w(
                    n,
                    80.0 - n as f64 * 0.5 / 7.0 + if n % 2 == 0 { 0.3 } else { -0.3 },
                )
            })
            .collect();
        let s = slope(&ws).unwrap() * 7.0;
        assert!((s + 0.5).abs() < 0.05, "{s}");
        assert_eq!(slope(&[w(0, 80.0)]), None);
    }
}
