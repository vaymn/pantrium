use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::invalid;
use crate::error::{Error, Result};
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

pub const BONUS_SHARE: f64 = 0.5;
pub const BONUS_CAP_KCAL: f64 = 400.0;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct Bonus {
    /// Total kcal burned by the day's activities.
    pub burned: f64,
    pub kcal: f64,
    pub carbs: f64,
    pub fat: f64,
}

/// Activity bonus: half of the burned kcal, capped, split 80 % carbs / 20 % fat.
pub fn activity_bonus(burned: f64) -> Bonus {
    let burned = burned.max(0.0);
    let kcal = (burned * BONUS_SHARE).round().min(BONUS_CAP_KCAL);
    Bonus {
        burned,
        kcal,
        carbs: (kcal * 0.8 / 4.0).round(),
        fat: (kcal * 0.2 / 9.0).round(),
    }
}

/// Daily goals adjusted by the day's activity bonus (protein unchanged).
pub fn adjusted(base: Macros, bonus: Bonus) -> Macros {
    Macros {
        kcal: base.kcal + bonus.kcal,
        protein: base.protein,
        carbs: base.carbs + bonus.carbs,
        fat: base.fat + bonus.fat,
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
    sqlx::query_as(
        "SELECT kcal, protein, carbs, fat, weight_kg, sport_in_goal, auto_adjust FROM goals WHERE user_id = $1",
    )
    .bind(user)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound)
}

/// Under the row lock: a weigh-in or the questionnaire saving meanwhile is not overwritten.
pub async fn update(pool: &PgPool, user: Uuid, p: GoalsPatch) -> Result<Goals> {
    let mut tx = pool.begin().await?;
    let cur: Goals = sqlx::query_as(
        "SELECT kcal, protein, carbs, fat, weight_kg, sport_in_goal, auto_adjust FROM goals WHERE user_id = $1 FOR UPDATE",
    )
    .bind(user)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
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
    sqlx::query("UPDATE goals SET kcal = $2, protein = $3, carbs = $4, fat = $5, weight_kg = $6, auto_adjust = $7 WHERE user_id = $1")
        .bind(user)
        .bind(g.kcal)
        .bind(g.protein)
        .bind(g.carbs)
        .bind(g.fat)
        .bind(g.weight_kg)
        .bind(g.auto_adjust)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bonus_is_half_and_capped() {
        assert_eq!(activity_bonus(300.0).kcal, 150.0);
        assert_eq!(activity_bonus(2000.0).kcal, 400.0);
        let b = activity_bonus(400.0);
        assert_eq!((b.carbs, b.fat), (40.0, 4.0));
    }

    #[test]
    fn adjusted_keeps_protein() {
        let base = Macros {
            kcal: 2200.0,
            protein: 140.0,
            carbs: 240.0,
            fat: 75.0,
        };
        let g = adjusted(base, activity_bonus(400.0));
        assert_eq!(
            g,
            Macros {
                kcal: 2400.0,
                protein: 140.0,
                carbs: 280.0,
                fat: 79.0
            }
        );
    }
}
