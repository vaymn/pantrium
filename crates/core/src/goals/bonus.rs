//! Activity bonus: logged activities raise the day's goal (pure, no database).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::Macros;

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
