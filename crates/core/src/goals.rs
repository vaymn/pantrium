use serde::{Deserialize, Serialize};

pub const BONUS_SHARE: f64 = 0.5;
pub const BONUS_CAP_KCAL: i32 = 400;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Macros {
    pub kcal: i32,
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
}

/// Activity bonus: half of the burned kcal, capped, split 80 % carbs / 20 % fat.
pub fn activity_bonus(burned_kcal: i32) -> Macros {
    let kcal = ((burned_kcal.max(0) as f64 * BONUS_SHARE).round() as i32).min(BONUS_CAP_KCAL);
    Macros {
        kcal,
        protein: 0.0,
        carbs: (kcal as f64 * 0.8 / 4.0).round(),
        fat: (kcal as f64 * 0.2 / 9.0).round(),
    }
}

/// Daily goals adjusted by the day's activity bonus.
pub fn goals_for_day(base: Macros, burned_kcal: i32) -> Macros {
    let b = activity_bonus(burned_kcal);
    Macros {
        kcal: base.kcal + b.kcal,
        protein: base.protein,
        carbs: base.carbs + b.carbs,
        fat: base.fat + b.fat,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bonus_is_half_and_capped() {
        assert_eq!(activity_bonus(300).kcal, 150);
        assert_eq!(activity_bonus(2000).kcal, 400);
        assert_eq!(activity_bonus(400).carbs, 40.0);
    }
}
