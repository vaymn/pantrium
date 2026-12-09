use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::{invalid, Result};

/// Deserializes an optional field that must not be `null` (absent = keep, value = set).
/// Use with `#[serde(default, deserialize_with = "...")]`.
pub(crate) fn present<'de, D, T>(d: D) -> std::result::Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(d).map(Some)
}

/// Deserializes a field where absent = keep (`None`) and `null` = clear (`Some(None)`).
/// Use with `#[serde(default, deserialize_with = "...")]`.
pub(crate) fn nullable<'de, D, T>(d: D) -> std::result::Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// Serde default for portion counts and scales: `#[serde(default = "crate::model::one")]`.
pub fn one() -> f64 {
    1.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, sqlx::Type)]
#[sqlx(type_name = "meal_slot", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum Slot {
    Breakfast,
    Lunch,
    Snack,
    Dinner,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Macros {
    pub kcal: f64,
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
}

impl std::ops::Add for Macros {
    type Output = Macros;

    fn add(self, o: Macros) -> Macros {
        Macros {
            kcal: self.kcal + o.kcal,
            protein: self.protein + o.protein,
            carbs: self.carbs + o.carbs,
            fat: self.fat + o.fat,
        }
    }
}

impl Macros {
    /// kcal rounded to the unit, grams to one decimal.
    pub fn rounded(self) -> Macros {
        Macros {
            kcal: self.kcal.round(),
            protein: r1(self.protein),
            carbs: r1(self.carbs),
            fat: r1(self.fat),
        }
    }
}

pub fn r1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

pub(crate) const NAME_MAX: usize = 80;

pub(crate) fn check_name(name: &str) -> Result<String> {
    let n = name.trim();
    if n.is_empty() {
        return invalid("name must not be empty");
    }
    if n.chars().count() > NAME_MAX {
        return invalid(format!("name must be at most {NAME_MAX} characters"));
    }
    Ok(n.to_string())
}

pub(crate) fn check_amount(field: &str, v: f64) -> Result<f64> {
    if !v.is_finite() || v < 0.0 {
        return invalid(format!("{field} must be a non-negative number"));
    }
    Ok(v)
}

/// [`check_amount`] with an upper bound (stated in the message with `unit`).
pub(crate) fn check_max(field: &str, v: f64, max: f64, unit: &str) -> Result<f64> {
    let v = check_amount(field, v)?;
    if v > max {
        return invalid(format!("{field} cannot exceed {max} {unit}"));
    }
    Ok(v)
}

/// Largest kcal and grams of each macro for one meal, or one portion of a dish.
pub(crate) const MEAL_KCAL_MAX: f64 = 20_000.0;
pub(crate) const MEAL_G_MAX: f64 = 2_000.0;

/// A macro of a meal or of a dish portion: kcal ≤ 20 000, grams ≤ 2 000.
pub(crate) fn check_meal_macro(field: &str, v: f64) -> Result<f64> {
    if field == "kcal" {
        check_max(field, v, MEAL_KCAL_MAX, "kcal")
    } else {
        check_max(field, v, MEAL_G_MAX, "g")
    }
}

pub(crate) fn clean_note(note: Option<String>) -> Option<String> {
    note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty())
}
