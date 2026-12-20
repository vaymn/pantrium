use chrono::NaiveDate;
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::activities::{self, Activity};
use crate::error::{invalid, Result};
use crate::goals::{self, auto, Bonus, Goals};
use crate::meals::{self, Meal};
use crate::model::{Macros, Slot};

#[derive(Debug, Serialize)]
pub struct DaySummary {
    pub day: NaiveDate,
    pub totals: Macros,
    /// Goals before the activity bonus.
    pub base_goals: Goals,
    /// Activity bonus of the day (zero when `base_goals.sport_in_goal`).
    pub bonus: Bonus,
    /// Goals adjusted by the activity bonus.
    pub goals: Macros,
    /// Adjusted kcal goal minus intake (negative when over).
    pub remaining_kcal: f64,
    /// Share of kcal from each macro (4/4/9 kcal per gram), in percent.
    pub split_pct: Option<Split>,
    pub slots: Vec<SlotTotal>,
    pub meals: Vec<Meal>,
    pub activities: Vec<Activity>,
    /// Goals adjusted automatically lately (#194), not yet acknowledged: tell the user (they can
    /// undo it in the app).
    pub goals_adjusted: Option<auto::Adjustment>,
}

#[derive(Debug, Serialize)]
pub struct Split {
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
}

#[derive(Debug, Serialize)]
pub struct SlotTotal {
    pub slot: Slot,
    pub kcal: f64,
}

pub fn split(t: Macros) -> Option<Split> {
    let total = t.protein * 4.0 + t.carbs * 4.0 + t.fat * 9.0;
    (total > 0.0).then(|| Split {
        protein: (t.protein * 400.0 / total).round(),
        carbs: (t.carbs * 400.0 / total).round(),
        fat: (t.fat * 900.0 / total).round(),
    })
}

/// The day as the app and the agent read it: the automatic adjustment (#194) runs first, then
/// the latest one not acknowledged yet is told in `goals_adjusted`.
pub async fn day(
    pool: &PgPool,
    user: Uuid,
    day: NaiveDate,
    today: NaiveDate,
) -> Result<DaySummary> {
    auto::run(pool, user, today).await?;
    let goals_adjusted = auto::pending(pool, user, today).await?;
    let meals = meals::list_day(pool, user, day).await?;
    let activities = activities::list_day(pool, user, day).await?;
    let base_goals = goals::get(pool, user).await?;
    let totals = meals
        .iter()
        .fold(Macros::default(), |t, m| t + m.macros())
        .rounded();
    let bonus = base_goals.bonus(activities.iter().map(|a| a.kcal).sum());
    let goals = goals::adjusted(base_goals.macros(), bonus);
    let slots = [Slot::Breakfast, Slot::Lunch, Slot::Snack, Slot::Dinner]
        .into_iter()
        .filter_map(|s| {
            let kcal: f64 = meals.iter().filter(|m| m.slot == s).map(|m| m.kcal).sum();
            meals
                .iter()
                .any(|m| m.slot == s)
                .then_some(SlotTotal { slot: s, kcal })
        })
        .collect();
    Ok(DaySummary {
        day,
        remaining_kcal: goals.kcal - totals.kcal,
        split_pct: split(totals),
        totals,
        base_goals,
        bonus,
        goals,
        slots,
        meals,
        activities,
        goals_adjusted,
    })
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct DayTotal {
    pub day: NaiveDate,
    pub kcal: f64,
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
    pub burned: f64,
    /// Number of activities logged that day.
    pub activity_count: i64,
    /// Goals adjusted by that day's activity bonus.
    pub goal_kcal: f64,
    pub goal_protein: f64,
    pub goal_carbs: f64,
    pub goal_fat: f64,
}

pub const MAX_RANGE_DAYS: i64 = 366;

/// Per-day totals over an inclusive range; days without entries are zero.
pub async fn range(
    pool: &PgPool,
    user: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<DayTotal>> {
    if to < from {
        return invalid("`to` must not be before `from`");
    }
    if (to - from).num_days() >= MAX_RANGE_DAYS {
        return invalid(format!("range must be under {MAX_RANGE_DAYS} days"));
    }
    let base = goals::get(pool, user).await?;
    let rows: Vec<(NaiveDate, f64, f64, f64, f64, f64, i64)> = sqlx::query_as(
        "SELECT d::date,
                COALESCE(m.kcal, 0), COALESCE(m.protein, 0), COALESCE(m.carbs, 0), COALESCE(m.fat, 0),
                COALESCE(a.kcal, 0), COALESCE(a.n, 0)
         FROM generate_series($2::date, $3::date, '1 day') d
         LEFT JOIN (SELECT day, SUM(kcal) kcal, SUM(protein) protein, SUM(carbs) carbs, SUM(fat) fat
                    FROM meals WHERE user_id = $1 AND day BETWEEN $2 AND $3 GROUP BY day) m ON m.day = d::date
         LEFT JOIN (SELECT day, SUM(kcal) kcal, COUNT(*) n FROM activities
                    WHERE user_id = $1 AND day BETWEEN $2 AND $3 GROUP BY day) a ON a.day = d::date
         ORDER BY d",
    )
    .bind(user)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(day, kcal, protein, carbs, fat, burned, activity_count)| {
            let t = Macros {
                kcal,
                protein,
                carbs,
                fat,
            }
            .rounded();
            let g = goals::adjusted(base.macros(), base.bonus(burned));
            DayTotal {
                day,
                kcal: t.kcal,
                protein: t.protein,
                carbs: t.carbs,
                fat: t.fat,
                burned,
                activity_count,
                goal_kcal: g.kcal,
                goal_protein: g.protein,
                goal_carbs: g.carbs,
                goal_fat: g.fat,
            }
        })
        .collect())
}
