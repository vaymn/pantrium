//! Goals recomputed from the saved answers with the latest trends (#193): weight and body fat.
//! Pure (no database); tested through [`super::expenditure::observe`], which proposes it.

use chrono::NaiveDate;
use schemars::JsonSchema;
use serde::Serialize;

use crate::profile;

/// Smallest kcal change worth proposing goals recomputed from the trends.
pub const UPDATE_MIN_KCAL: f64 = 50.0;

/// A value of the answers before and after the update.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema, PartialEq)]
pub struct Delta {
    pub before: Option<f64>,
    pub after: f64,
}

/// Goals recomputed from the saved answers with the latest trends: weight and body fat.
#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq)]
pub struct GoalUpdate {
    /// The answers to save: the saved ones with the trends.
    pub answers: profile::Answers,
    /// The questionnaire's result for these answers (the goals to save).
    pub estimate: profile::Estimate,
    /// New kcal goal − current kcal goal.
    pub kcal_change: f64,
    /// Weight (kg) of the answers → trend of the weigh-ins, when it changed.
    pub weight_kg: Option<Delta>,
    /// Body fat (%) of the answers → trend of the readings, when it changed.
    pub body_fat_pct: Option<Delta>,
}

/// The saved answers with the latest trends: weight, and body fat when readings give one.
pub(crate) fn with_trends(
    a: &profile::Answers,
    trend_kg: Option<f64>,
    fat: Option<f64>,
) -> profile::Answers {
    let mut current = a.clone();
    if let Some(t) = trend_kg {
        current.weight_kg = t;
    }
    if let Some(f) = fat {
        current.body_fat_pct = Some(f);
    }
    current
}

/// Goals recomputed with the trends, when a trend changed the answers and the kcal goal moves by
/// [`UPDATE_MIN_KCAL`] or more. The trends themselves must move the estimate that much: goals set
/// by hand away from the estimate are not undone because of a 0.1 kg change.
pub(crate) fn goal_update(
    a: &profile::Answers,
    trend_kg: Option<f64>,
    fat: Option<f64>,
    goal_kcal: f64,
    today: NaiveDate,
) -> Option<GoalUpdate> {
    let answers = with_trends(a, trend_kg, fat);
    let moved = |x: f64, y: f64| (x * 10.0).round() != (y * 10.0).round();
    let weight_kg = moved(answers.weight_kg, a.weight_kg).then_some(Delta {
        before: Some(a.weight_kg),
        after: answers.weight_kg,
    });
    let body_fat_pct = match (a.body_fat_pct, answers.body_fat_pct) {
        (before, Some(after)) if before.is_none_or(|b| moved(b, after)) => {
            Some(Delta { before, after })
        }
        _ => None,
    };
    if weight_kg.is_none() && body_fat_pct.is_none() {
        return None;
    }
    // Answers the questionnaire would now refuse: nothing to propose.
    let estimate = profile::estimate(&answers, today).ok()?;
    let saved = profile::estimate(a, today).ok()?;
    let kcal_change = (estimate.kcal - goal_kcal).round();
    let by_trends = (estimate.kcal - saved.kcal).round();
    (kcal_change.abs() >= UPDATE_MIN_KCAL && by_trends.abs() >= UPDATE_MIN_KCAL).then_some(
        GoalUpdate {
            answers,
            estimate,
            kcal_change,
            weight_kg,
            body_fat_pct,
        },
    )
}
