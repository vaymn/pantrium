//! Daily goals: everything that decides them lives here.
//!
//! - [`Goals`]: the targets (kcal, protein, carbs, fat), the body weight (it follows the weigh-in
//!   trend), `sport_in_goal` and `auto_adjust`; [`update`] is the user's own change;
//! - [`bonus`](activity_bonus): logged activities raise the day's goal (unless sport is in it);
//! - the questionnaire ([`crate::profile`]) proposes goals, saved by `profile::apply`;
//! - [`expenditure`]: what the weigh-ins reveal, and the proposal it may make (#124);
//! - [`recompute`]: the saved answers with the weight and body fat trends (#193);
//! - [`auto`]: that update applied automatically, when the user turned it on (#194). Triggered by
//!   the day view and after a weigh-in or a body fat reading.
//!
//! `store` holds the only SQL on the `goals` table.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

pub mod auto;
mod bonus;
pub mod expenditure;
pub mod recompute;
pub(crate) mod store;

pub use bonus::{activity_bonus, adjusted, Bonus, BONUS_CAP_KCAL, BONUS_SHARE};

use crate::db::Lock;
use crate::error::{invalid, Result};
use crate::model::{check_max, patch, patch_nullable, Macros};

/// A daily goal: kcal 800–10 000, each macro ≤ 1 000 g. Shared with the questionnaire.
pub(crate) fn check_goal(field: &str, v: f64) -> Result<f64> {
    if field == "kcal" {
        let v = check_max(field, v, 10_000.0, "kcal")?;
        if v < 800.0 {
            return invalid("kcal must be at least 800");
        }
        Ok(v.round())
    } else {
        check_max(field, v, 1_000.0, "g")
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, sqlx::FromRow, PartialEq)]
pub struct Goals {
    /// Daily energy goal, in kcal (before the activity bonus).
    pub kcal: f64,
    /// Daily protein goal, in grams.
    pub protein: f64,
    /// Daily carbohydrate goal, in grams.
    pub carbs: f64,
    /// Daily fat goal, in grams.
    pub fat: f64,
    /// Body weight in kg, used by the agent to estimate activities.
    pub weight_kg: Option<f64>,
    /// Where sport is counted, never both. false: the base goal excludes sport, so logged
    /// activities raise the day's goal (half the burned kcal, capped at 400). true: the base
    /// goal already includes the usual sport (onboarding: "je ne note pas mes séances"), so
    /// logged activities add nothing.
    #[serde(default)]
    pub sport_in_goal: bool,
    /// Goals recomputed from the weight and body fat trends are applied automatically, at most
    /// once every 7 days (#194). Change it only at the user's request.
    #[serde(default)]
    pub auto_adjust: bool,
}

impl Goals {
    /// The day's activity bonus for these goals (none when sport is in the goal).
    pub fn bonus(&self, burned: f64) -> Bonus {
        activity_bonus(if self.sport_in_goal { 0.0 } else { burned })
    }

    pub fn macros(&self) -> Macros {
        Macros {
            kcal: self.kcal,
            protein: self.protein,
            carbs: self.carbs,
            fat: self.fat,
        }
    }
}

/// Partial update of goals.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GoalsPatch {
    /// Daily energy goal, in kcal (800–10 000).
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub kcal: Option<f64>,
    /// Daily protein goal, in grams.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub protein: Option<f64>,
    /// Daily carbohydrate goal, in grams.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub carbs: Option<f64>,
    /// Daily fat goal, in grams.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub fat: Option<f64>,
    /// Body weight, in kg (30–300). `null` clears it.
    #[serde(default, deserialize_with = "crate::model::nullable")]
    #[schemars(with = "Option<f64>")]
    pub weight_kg: Option<Option<f64>>,
    /// Apply recomputed goals automatically (at most once every 7 days, the user is told and can
    /// undo). Change it only at the user's request.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "bool")]
    pub auto_adjust: Option<bool>,
}

pub async fn get(pool: &PgPool, user: Uuid) -> Result<Goals> {
    store::read(pool, user, Lock::No).await
}

/// Under the row lock: a weigh-in or the questionnaire saving meanwhile is not overwritten.
pub async fn update(pool: &PgPool, user: Uuid, p: GoalsPatch) -> Result<Goals> {
    let mut tx = pool.begin().await?;
    let cur = store::read(&mut *tx, user, Lock::ForUpdate).await?;
    let pick = |f: &str, v: Option<f64>, d: f64| patch(v, d, |v| check_goal(f, v));
    let g = Goals {
        kcal: pick("kcal", p.kcal, cur.kcal)?,
        protein: pick("protein", p.protein, cur.protein)?,
        carbs: pick("carbs", p.carbs, cur.carbs)?,
        fat: pick("fat", p.fat, cur.fat)?,
        weight_kg: patch_nullable(p.weight_kg, cur.weight_kg, crate::weights::check_kg)?,
        sport_in_goal: cur.sport_in_goal,
        auto_adjust: p.auto_adjust.unwrap_or(cur.auto_adjust),
    };
    store::write(&mut *tx, user, &g).await?;
    tx.commit().await?;
    Ok(g)
}
