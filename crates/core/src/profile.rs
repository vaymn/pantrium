//! Onboarding questionnaire (#119): from a few answers, propose daily goals.
//!
//! Method (validated with the user, see issue #119):
//! - resting expenditure: Mifflin-St Jeor; when a body shape (or a body-fat %) is given, the mean
//!   of Mifflin and Cunningham (fat-free mass based), which corrects muscular people upwards while
//!   halving the effect of a rough estimate;
//! - × activity level of work and daily life **without sport** (FAO/WHO/UNU 2004 bands);
//! - sport is added per logged session by the activity bonus; users who do not log sessions get
//!   their usual sport in the goal instead (half its net MET energy) and no bonus;
//! - × a personal adjustment (−20 % … +20 %), then the aim: deficit / surplus from the pace
//!   (7 700 kcal per kg), capped, with a kcal floor;
//! - protein per kg of a reference weight (from fat-free mass), fat 30 % of kcal, carbs the rest.
//!
//! Everything here is pure and tested on reference profiles; storage is at the bottom.

use chrono::{Datelike, NaiveDate};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Sex {
    Male,
    Female,
    /// Not stated: the mean of the male and female equations.
    Unspecified,
}

/// Physical activity at work and in daily life, **excluding sport**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Work {
    /// Seated: office, remote work, driving.
    Seated,
    /// Seated with moving around: teacher, office + commuting on foot or by bike.
    SeatedMoving,
    /// Standing, walking: sales, care, service, kitchen.
    Standing,
    /// Manual: craftsperson, warehouse, gardener.
    Manual,
    /// Heavy manual: construction, farming, removals.
    HeavyManual,
}

impl Work {
    /// Physical activity level (total / resting expenditure) without sport, from the FAO/WHO/UNU
    /// factorial method (8 h sleep, 8 h work, 8 h daily life).
    pub fn pal(self) -> f64 {
        match self {
            Work::Seated => 1.40,
            Work::SeatedMoving => 1.50,
            Work::Standing => 1.65,
            Work::Manual => 1.85,
            Work::HeavyManual => 2.05,
        }
    }
}

/// Walking outside work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Walking {
    Low,
    Medium,
    High,
}

/// Self-described body shape, mapped to a body-fat percentage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Body {
    /// Very lean, muscles clearly visible.
    VeryLean,
    /// Lean, rather athletic.
    Lean,
    Average,
    /// A little overweight.
    Overweight,
    /// Clearly overweight.
    Obese,
    /// "Je ne sais pas": body fat estimated from BMI, age and sex (Deurenberg 1991).
    Unknown,
}

impl Body {
    /// Body-fat % for (male, female); `None` for `Unknown`.
    fn fat(self) -> Option<(f64, f64)> {
        match self {
            Body::VeryLean => Some((10.0, 18.0)),
            Body::Lean => Some((15.0, 23.0)),
            Body::Average => Some((21.0, 30.0)),
            Body::Overweight => Some((27.0, 36.0)),
            Body::Obese => Some((34.0, 43.0)),
            Body::Unknown => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SportKind {
    Walking,
    Cycling,
    Running,
    Swimming,
    Strength,
    TeamSport,
    Other,
}

impl SportKind {
    /// Typical MET (Compendium of Physical Activities, moderate pace).
    pub fn met(self) -> f64 {
        match self {
            SportKind::Walking => 4.3,
            SportKind::Cycling => 6.8,
            SportKind::Running => 9.8,
            SportKind::Swimming => 5.8,
            SportKind::Strength => 5.0,
            SportKind::TeamSport => 7.0,
            SportKind::Other => 5.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sport {
    pub kind: SportKind,
    /// Sessions per week.
    pub sessions_per_week: f64,
    /// Minutes per session.
    pub minutes: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Aim {
    Lose,
    Maintain,
    Gain,
}

/// Health situations that change what is proposed (no loss goal, or a warning).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    /// Pregnant or breastfeeding: needs go up, no loss goal.
    Pregnant,
    /// Treated diabetes.
    Diabetes,
    /// Kidney disease: no high protein.
    Kidney,
    /// History of eating disorder.
    EatingDisorder,
}

/// The questionnaire's answers. Also stored as JSONB (`profiles.answers`): no
/// `deny_unknown_fields`, and any field added later needs `#[serde(default)]`, so rows saved by an
/// older version still decode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Answers {
    pub sex: Sex,
    /// Year of birth (adults only).
    pub birth_year: i32,
    /// Height, in cm.
    pub height_cm: f64,
    /// Current body weight, in kg.
    pub weight_kg: f64,
    pub body: Body,
    /// Measured body fat, in % (scale, DXA). Replaces `body` when given.
    #[serde(default)]
    pub body_fat_pct: Option<f64>,
    pub work: Work,
    pub walking: Walking,
    /// The user logs their sport sessions (default). If false, usual sport goes into the goal
    /// and the per-session activity bonus is off.
    pub logs_sport: bool,
    /// Usual sport, used only when `logs_sport` is false.
    #[serde(default)]
    pub sports: Vec<Sport>,
    pub aim: Aim,
    /// Pace for lose / gain, in kg per week (ignored for maintain).
    #[serde(default)]
    pub pace_kg_week: f64,
    /// Personal adjustment of the estimated expenditure, in %: −20 to +20, step 5.
    #[serde(default)]
    pub adjust_pct: i32,
    #[serde(default)]
    pub conditions: Vec<Condition>,
}

/// Proposed goals with every step of the computation, for the explanation shown to the user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Estimate {
    pub age: i32,
    pub bmi: f64,
    /// Body fat used, in %.
    pub body_fat_pct: f64,
    /// Reference weight for protein and fat minimum, in kg.
    pub reference_weight_kg: f64,
    pub bmr_mifflin: f64,
    /// Cunningham (fat-free mass), when a body shape or body fat was given.
    pub bmr_cunningham: Option<f64>,
    /// Resting expenditure retained, in kcal/day.
    pub bmr: f64,
    /// Activity level of work and daily life (without sport).
    pub pal: f64,
    /// Usual sport included in the goal, in kcal/day (0 when sessions are logged).
    pub sport_kcal: f64,
    pub adjust_pct: i32,
    /// Maintenance expenditure: (bmr × pal + sport) × (1 + adjust), in kcal/day.
    pub maintenance: f64,
    /// The aim applied (a loss is refused in some situations, then `maintain`).
    pub aim: Aim,
    /// Pace actually reached, in kg per week (negative = loss).
    pub pace_kg_week: f64,
    /// The kcal floor raised the goal (the pace is then slower than asked).
    pub floor_applied: bool,
    pub kcal: f64,
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
    /// Sport is in the goal: the activity bonus is off.
    pub sport_in_goal: bool,
    /// Warnings to show, in French.
    pub warnings: Vec<String>,
}

pub const KCAL_PER_KG: f64 = 7700.0;
const FAT_SHARE: f64 = 0.30;
const MIN_CARBS: f64 = 130.0;

fn check(field: &str, v: f64, min: f64, max: f64) -> Result<f64> {
    if v.is_finite() && (min..=max).contains(&v) {
        Ok(v)
    } else {
        Err(Error::Validation(format!("{field} : entre {min} et {max}")))
    }
}

/// `(male, female)` blended by sex; unspecified = mean.
fn by_sex(sex: Sex, (m, f): (f64, f64)) -> f64 {
    match sex {
        Sex::Male => m,
        Sex::Female => f,
        Sex::Unspecified => (m + f) / 2.0,
    }
}

fn round_to(v: f64, step: f64) -> f64 {
    (v / step).round() * step
}

/// Proposed goals for these answers, as of `today` (for the age).
pub fn estimate(a: &Answers, today: NaiveDate) -> Result<Estimate> {
    if !(1900..=today.year()).contains(&a.birth_year) {
        return Err(Error::Validation("année de naissance invalide".into()));
    }
    let age = today.year() - a.birth_year;
    if age < 18 {
        return Err(Error::Validation(
            "le questionnaire est réservé aux adultes (18 ans et plus)".into(),
        ));
    }
    if age > 110 {
        return Err(Error::Validation("année de naissance invalide".into()));
    }
    let h = check("taille (cm)", a.height_cm, 120.0, 230.0)?;
    let w = check("poids (kg)", a.weight_kg, 30.0, 300.0)?;
    if !(-20..=20).contains(&a.adjust_pct) || a.adjust_pct % 5 != 0 {
        return Err(Error::Validation(
            "ajustement : de −20 % à +20 %, par pas de 5".into(),
        ));
    }
    for s in &a.sports {
        check("séances par semaine", s.sessions_per_week, 0.0, 14.0)?;
        check("minutes par séance", s.minutes, 0.0, 300.0)?;
    }
    // Sport in the goal turns the per-session bonus off: only with some sport to put there.
    if !a.logs_sport
        && !a
            .sports
            .iter()
            .any(|s| s.sessions_per_week > 0.0 && s.minutes > 0.0)
    {
        return Err(Error::Validation(
            "indique ton sport habituel, ou choisis « je note mes séances »".into(),
        ));
    }
    let has = |c| a.conditions.contains(&c);
    let agef = age as f64;
    let bmi = w / (h / 100.0).powi(2);
    let mut warnings = Vec::new();

    // Body fat: measured > shape > estimated from BMI (Deurenberg 1991).
    let given = match a.body_fat_pct {
        Some(p) => Some(check("masse grasse (%)", p, 3.0, 70.0)?),
        None => a.body.fat().map(|f| by_sex(a.sex, f)),
    };
    let male = by_sex(a.sex, (1.0, 0.0));
    let body_fat = given
        .unwrap_or(1.2 * bmi + 0.23 * agef - 10.8 * male - 5.4)
        .clamp(3.0, 70.0);
    let ffm = w * (1.0 - body_fat / 100.0);

    // Resting expenditure.
    let mifflin = 10.0 * w + 6.25 * h - 5.0 * agef + by_sex(a.sex, (5.0, -161.0));
    // Cunningham is little validated at very high body fat: the fat-free mass it uses is
    // computed with body fat capped (45 % men / 55 % women).
    let cunningham = given.map(|_| {
        let capped = body_fat.min(by_sex(a.sex, (45.0, 55.0)));
        500.0 + 22.0 * w * (1.0 - capped / 100.0)
    });
    let bmr = cunningham.map_or(mifflin, |c| (mifflin + c) / 2.0);

    // Activity of work and daily life, within the FAO bands (1.40 – 2.39).
    let walk = match a.walking {
        Walking::Low => -0.05,
        Walking::Medium => 0.0,
        Walking::High => 0.10,
    };
    let pal = (a.work.pal() + walk).clamp(1.40, 2.39);

    // Usual sport in the goal only when sessions are not logged: half its net energy
    // ((MET − 1) avoids counting rest twice; half for compensation and overestimation).
    let sport_in_goal = !a.logs_sport;
    let sport_kcal = if sport_in_goal {
        a.sports
            .iter()
            .map(|s| (s.kind.met() - 1.0) * w * s.minutes / 60.0 * s.sessions_per_week / 7.0)
            .sum::<f64>()
            * 0.5
    } else {
        0.0
    };
    let maintenance = (bmr * pal + sport_kcal) * (1.0 + a.adjust_pct as f64 / 100.0);

    // Aim.
    let mut aim = a.aim;
    let sex_floor = by_sex(a.sex, (1500.0, 1200.0));
    if aim == Aim::Lose {
        let reason = if bmi < 18.5 {
            Some("IMC inférieur à 18,5 : pas d'objectif de perte de poids, maintien proposé.")
        } else if has(Condition::Pregnant) {
            Some("Grossesse ou allaitement : pas d'objectif de perte de poids, maintien proposé.")
        } else if has(Condition::EatingDisorder) {
            Some("Antécédent de trouble alimentaire : pas d'objectif de perte de poids, maintien proposé.")
        } else if maintenance <= sex_floor {
            Some("Dépense estimée sous le plancher conseillé : pas de déficit proposé, maintien. Plus d'activité aide à perdre du poids.")
        } else {
            None
        };
        if let Some(r) = reason {
            warnings.push(r.to_string());
            aim = Aim::Maintain;
        }
    }
    let pace = if aim == Aim::Maintain {
        0.0
    } else {
        check("rythme (kg / semaine)", a.pace_kg_week, 0.0, 1.0)?
    };
    let floor = sex_floor;
    let (raw, floor_applied) = match aim {
        Aim::Maintain => (maintenance, false),
        Aim::Lose => {
            // At most 1 % of body weight per week, and a deficit of at most 25 %.
            let deficit = (pace.min(0.01 * w) * KCAL_PER_KG / 7.0).min(0.25 * maintenance);
            let k = maintenance - deficit;
            (k.max(floor), k < floor)
        }
        Aim::Gain => {
            // At most 0.5 % of body weight per week, and a surplus of at most 15 %.
            let surplus = (pace.min(0.005 * w) * KCAL_PER_KG / 7.0).min(0.15 * maintenance);
            (maintenance + surplus, false)
        }
    };
    let kcal = round_to(raw, 50.0);
    let pace_kg_week = ((kcal - maintenance) * 7.0 / KCAL_PER_KG * 100.0).round() / 100.0;

    // Macros, per kg of a reference weight: one's own weight up to the top of the healthy
    // body-fat range (25 % men / 32 % women), the weight at that body fat beyond it.
    let typical = by_sex(a.sex, (25.0, 32.0));
    let reference = w.min(ffm / (1.0 - typical / 100.0));
    let mut per_kg: f64 = match aim {
        Aim::Lose => 1.8,
        Aim::Maintain => 1.4,
        Aim::Gain => 1.6,
    };
    if age >= 65 {
        per_kg = per_kg.max(1.2);
    }
    if has(Condition::Kidney) {
        per_kg = 0.8;
    }
    let protein = round_to((per_kg * reference).min(0.35 * kcal / 4.0), 5.0);
    let mut fat = (FAT_SHARE * kcal / 9.0).max(0.8 * reference);
    if (kcal - 4.0 * protein - 9.0 * fat) / 4.0 < MIN_CARBS {
        fat = ((kcal - 4.0 * protein - 4.0 * MIN_CARBS) / 9.0).max(0.8 * reference);
    }
    let fat = round_to(fat, 5.0);
    let carbs = round_to(((kcal - 4.0 * protein - 9.0 * fat) / 4.0).max(0.0), 5.0);
    if carbs < MIN_CARBS {
        warnings.push(format!(
            "Glucides sous {MIN_CARBS} g par jour avec cet objectif : un objectif moins bas est préférable."
        ));
    }

    // Warnings.
    let lean = matches!(a.body, Body::VeryLean | Body::Lean) && a.body_fat_pct.is_none();
    if bmi >= 35.0 && !lean {
        warnings.push(
            "IMC de 35 ou plus : un suivi médical est recommandé pour perdre du poids.".into(),
        );
    } else if bmi >= 30.0 && lean {
        warnings.push("IMC élevé mais silhouette sèche : l'IMC ne distingue pas le muscle de la masse grasse.".into());
    }
    if has(Condition::Pregnant) && a.aim != Aim::Lose {
        warnings.push("Grossesse ou allaitement : les besoins augmentent, demande conseil à ton médecin ou ta sage-femme.".into());
    }
    if has(Condition::Diabetes) {
        warnings.push("Diabète traité : réduire les apports peut provoquer des hypoglycémies, à voir avec ton médecin.".into());
    }
    if has(Condition::Kidney) {
        warnings.push(
            "Maladie rénale : protéines limitées à 0,8 g/kg, à valider avec ton médecin.".into(),
        );
    }
    if has(Condition::EatingDisorder) {
        warnings.push("Compter les calories peut être difficile après un trouble alimentaire : parles-en à un professionnel.".into());
    }
    if floor_applied {
        warnings.push(format!(
            "Objectif relevé au plancher de {} kcal : la perte sera plus lente que demandé.",
            floor.round()
        ));
    }

    Ok(Estimate {
        age,
        bmi: (bmi * 10.0).round() / 10.0,
        body_fat_pct: (body_fat * 10.0).round() / 10.0,
        reference_weight_kg: (reference * 10.0).round() / 10.0,
        bmr_mifflin: mifflin.round(),
        bmr_cunningham: cunningham.map(f64::round),
        bmr: bmr.round(),
        pal: (pal * 100.0).round() / 100.0,
        sport_kcal: sport_kcal.round(),
        adjust_pct: a.adjust_pct,
        maintenance: maintenance.round(),
        aim,
        pace_kg_week,
        floor_applied,
        kcal,
        protein,
        carbs,
        fat,
        sport_in_goal,
        warnings,
    })
}

// ---- Storage ----

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct Profile {
    /// Last saved answers, if any.
    pub answers: Option<Answers>,
    /// The onboarding banner was dismissed ("Plus tard").
    pub dismissed: bool,
}

pub async fn get(pool: &PgPool, user: Uuid) -> Result<Profile> {
    let row: Option<(Option<sqlx::types::Json<Answers>>, bool)> =
        sqlx::query_as("SELECT answers, dismissed FROM profiles WHERE user_id = $1")
            .bind(user)
            .fetch_optional(pool)
            .await?;
    Ok(match row {
        Some((answers, dismissed)) => Profile {
            answers: answers.map(|a| a.0),
            dismissed,
        },
        None => Profile {
            answers: None,
            dismissed: false,
        },
    })
}

pub async fn dismiss(pool: &PgPool, user: Uuid) -> Result<Profile> {
    sqlx::query(
        "INSERT INTO profiles (user_id, dismissed) VALUES ($1, true)
         ON CONFLICT (user_id) DO UPDATE SET dismissed = true",
    )
    .bind(user)
    .execute(pool)
    .await?;
    get(pool, user).await
}

/// What the user saves after reviewing the proposal: the answers, and the goals they kept
/// (possibly edited by hand).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Apply {
    pub answers: Answers,
    /// Daily energy goal, in kcal.
    pub kcal: f64,
    /// Daily protein goal, in grams.
    pub protein: f64,
    /// Daily carbohydrate goal, in grams.
    pub carbs: f64,
    /// Daily fat goal, in grams.
    pub fat: f64,
}

/// Saves the answers and the goals in one transaction (goals, weight and whether sport is in
/// the goal, which turns the activity bonus off).
pub async fn apply(
    pool: &PgPool,
    user: Uuid,
    p: Apply,
    today: NaiveDate,
) -> Result<crate::goals::Goals> {
    let e = estimate(&p.answers, today)?;
    let amount = |f: &str, v: f64| crate::model::check_amount(f, v);
    let (kcal, protein, carbs, fat) = (
        amount("kcal", p.kcal)?.round(),
        amount("protein", p.protein)?,
        amount("carbs", p.carbs)?,
        amount("fat", p.fat)?,
    );
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO profiles (user_id, answers, updated_at) VALUES ($1, $2, now())
         ON CONFLICT (user_id) DO UPDATE SET answers = $2, updated_at = now()",
    )
    .bind(user)
    .bind(sqlx::types::Json(&p.answers))
    .execute(&mut *tx)
    .await?;
    let g: crate::goals::Goals = sqlx::query_as(
        "UPDATE goals SET kcal = $2, protein = $3, carbs = $4, fat = $5, weight_kg = $6, sport_in_goal = $7
         WHERE user_id = $1 RETURNING kcal, protein, carbs, fat, weight_kg, sport_in_goal",
    )
    .bind(user)
    .bind(kcal)
    .bind(protein)
    .bind(carbs)
    .bind(fat)
    .bind(p.answers.weight_kg)
    .bind(e.sport_in_goal)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    tx.commit().await?;
    Ok(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 6, 1).unwrap()
    }

    fn base() -> Answers {
        Answers {
            sex: Sex::Male,
            birth_year: 1996, // 30
            height_cm: 180.0,
            weight_kg: 80.0,
            body: Body::Unknown,
            body_fat_pct: None,
            work: Work::Seated,
            walking: Walking::Medium,
            logs_sport: true,
            sports: vec![],
            aim: Aim::Maintain,
            pace_kg_week: 0.0,
            adjust_pct: 0,
            conditions: vec![],
        }
    }

    #[test]
    fn mifflin_reference_profiles() {
        // Man 30 y, 180 cm, 80 kg: 800 + 1125 − 150 + 5 = 1780.
        assert_eq!(estimate(&base(), today()).unwrap().bmr, 1780.0);
        // Woman 45 y, 165 cm, 70 kg: 700 + 1031.25 − 225 − 161 = 1345.25.
        let w = Answers {
            sex: Sex::Female,
            birth_year: 1981,
            height_cm: 165.0,
            weight_kg: 70.0,
            ..base()
        };
        assert_eq!(estimate(&w, today()).unwrap().bmr, 1345.0);
        // Unspecified: constant −78.
        let u = Answers {
            sex: Sex::Unspecified,
            ..base()
        };
        assert_eq!(estimate(&u, today()).unwrap().bmr, 1697.0);
    }

    #[test]
    fn office_worker_maintains_without_sport_in_goal() {
        // Man 30 y, 178 cm, 75 kg, office, runs (logged): 1718 × 1.40 = 2405 → 2400.
        let a = Answers {
            height_cm: 178.0,
            weight_kg: 75.0,
            sports: vec![Sport {
                kind: SportKind::Running,
                sessions_per_week: 3.0,
                minutes: 45.0,
            }],
            ..base()
        };
        let e = estimate(&a, today()).unwrap();
        assert_eq!((e.bmr, e.maintenance, e.kcal), (1718.0, 2405.0, 2400.0));
        assert_eq!((e.sport_kcal, e.sport_in_goal), (0.0, false));
        // Protein 1.4 × 75 = 105; fat 30 % = 80; carbs (2400 − 420 − 720) / 4 = 315.
        assert_eq!((e.protein, e.fat, e.carbs), (105.0, 80.0, 315.0));
    }

    #[test]
    fn sport_goes_into_the_goal_only_when_sessions_are_not_logged() {
        let a = Answers {
            height_cm: 178.0,
            weight_kg: 75.0,
            logs_sport: false,
            sports: vec![Sport {
                kind: SportKind::Running,
                sessions_per_week: 3.0,
                minutes: 45.0,
            }],
            ..base()
        };
        let e = estimate(&a, today()).unwrap();
        // (9.8 − 1) × 75 × 0.75 h × 3 / 7 = 212.1 kcal/day, half of it: 106.
        assert_eq!(e.sport_kcal, 106.0);
        assert!(e.sport_in_goal);
        assert_eq!(e.maintenance, 2511.0);
    }

    #[test]
    fn construction_worker_loses_half_a_kilo_a_week() {
        // Man 35 y, 178 cm, 80 kg, heavy manual: 1742.5 × 2.05 = 3572; −550 → 3022 → 3000.
        let a = Answers {
            birth_year: 1991,
            height_cm: 178.0,
            work: Work::HeavyManual,
            aim: Aim::Lose,
            pace_kg_week: 0.5,
            ..base()
        };
        let e = estimate(&a, today()).unwrap();
        assert_eq!((e.bmr, e.maintenance, e.kcal), (1743.0, 3572.0, 3000.0));
        assert_eq!((e.protein, e.fat, e.carbs), (145.0, 100.0, 380.0));
        assert!(!e.floor_applied);
    }

    #[test]
    fn body_shape_blends_mifflin_and_cunningham() {
        // Muscular man 30 y, 180 cm, 95 kg, lean (15 %): Mifflin 1930, Cunningham 2276.5.
        let a = Answers {
            weight_kg: 95.0,
            body: Body::Lean,
            ..base()
        };
        let e = estimate(&a, today()).unwrap();
        assert_eq!(
            (e.bmr_mifflin, e.bmr_cunningham, e.bmr),
            (1930.0, Some(2277.0), 2103.0)
        );
        // Reference weight min(95, 80.75 / 0.75) = 95: protein on his own weight.
        assert_eq!(e.reference_weight_kg, 95.0);
        // BMI 29.3, lean: no obesity warning.
        assert!(e.warnings.is_empty(), "{:?}", e.warnings);
    }

    #[test]
    fn much_fat_lowers_protein_reference_and_caps_cunningham() {
        // Man 29 y, 175 cm, 100 kg, measured 50 %: Cunningham on 45 % → 500 + 22 × 55 = 1710.
        let a = Answers {
            birth_year: 1997,
            height_cm: 175.0,
            weight_kg: 100.0,
            body_fat_pct: Some(50.0),
            aim: Aim::Lose,
            pace_kg_week: 0.5,
            ..base()
        };
        let e = estimate(&a, today()).unwrap();
        assert_eq!((e.bmr_mifflin, e.bmr_cunningham), (1954.0, Some(1710.0)));
        assert_eq!(e.bmr, 1832.0);
        // Reference weight 50 / 0.75 = 66.7 kg: protein 1.8 × 66.7 = 120 (not 180).
        assert_eq!(e.reference_weight_kg, 66.7);
        assert_eq!(e.protein, 120.0);
        // Fat minimum on the reference weight (53 g), not on 100 kg: 30 % of kcal wins.
        assert_eq!(e.fat, round_to(0.3 * e.kcal / 9.0, 5.0));
    }

    #[test]
    fn unknown_body_uses_mifflin_and_bmi_body_fat() {
        // Deurenberg, man 30 y, BMI 24.69: 1.2 × 24.69 + 6.9 − 10.8 − 5.4 = 20.3 %.
        let e = estimate(&base(), today()).unwrap();
        assert_eq!(e.body_fat_pct, 20.3);
        assert_eq!(e.bmr_cunningham, None);
    }

    #[test]
    fn caps_and_floor() {
        // 1 kg/week asked at 60 kg: capped at 1 % (0.6 kg) and at 25 %; woman floor 1200.
        let a = Answers {
            sex: Sex::Female,
            birth_year: 1966,
            height_cm: 155.0,
            weight_kg: 60.0,
            aim: Aim::Lose,
            pace_kg_week: 1.0,
            ..base()
        };
        let e = estimate(&a, today()).unwrap();
        // Mifflin 600 + 968.75 − 300 − 161 = 1107.75; × 1.40 = 1550.85; 25 % = 387.7 → 1163 < 1200.
        assert_eq!(e.maintenance, 1551.0);
        assert!(e.floor_applied);
        assert_eq!(e.kcal, 1200.0);
        assert!(
            e.pace_kg_week > -0.33 && e.pace_kg_week < -0.3,
            "{}",
            e.pace_kg_week
        );
        // Gain capped at 0.5 % of weight and 15 %.
        let g = estimate(
            &Answers {
                aim: Aim::Gain,
                pace_kg_week: 1.0,
                ..base()
            },
            today(),
        )
        .unwrap();
        assert!(g.kcal - g.maintenance <= 0.15 * g.maintenance + 25.0);
    }

    #[test]
    fn personal_adjustment_scales_maintenance() {
        let e = estimate(
            &Answers {
                adjust_pct: -10,
                ..base()
            },
            today(),
        )
        .unwrap();
        // 1780 × 1.40 = 2492 × 0.9 = 2242.8.
        assert_eq!(e.maintenance, 2243.0);
        assert!(estimate(
            &Answers {
                adjust_pct: 7,
                ..base()
            },
            today()
        )
        .is_err());
        assert!(estimate(
            &Answers {
                adjust_pct: 25,
                ..base()
            },
            today()
        )
        .is_err());
    }

    #[test]
    fn safety_rules() {
        // Minors refused.
        assert!(estimate(
            &Answers {
                birth_year: 2010,
                ..base()
            },
            today()
        )
        .is_err());
        // Underweight: no loss goal.
        let thin = Answers {
            weight_kg: 55.0,
            aim: Aim::Lose,
            pace_kg_week: 0.5,
            ..base()
        };
        let e = estimate(&thin, today()).unwrap();
        assert_eq!(
            (e.aim, e.kcal),
            (Aim::Maintain, round_to(e.maintenance, 50.0))
        );
        assert!(e.warnings[0].contains("18,5"));
        // Pregnancy: no loss either.
        let p = Answers {
            conditions: vec![Condition::Pregnant],
            aim: Aim::Lose,
            pace_kg_week: 0.5,
            ..base()
        };
        assert_eq!(estimate(&p, today()).unwrap().aim, Aim::Maintain);
        // Kidney disease: protein 0.8 g/kg.
        let k = Answers {
            conditions: vec![Condition::Kidney],
            ..base()
        };
        assert_eq!(estimate(&k, today()).unwrap().protein, 65.0);
        // Sport in the goal needs some sport.
        assert!(estimate(
            &Answers {
                logs_sport: false,
                ..base()
            },
            today()
        )
        .is_err());
        // Absurd birth years are rejected, not overflowed.
        assert!(estimate(
            &Answers {
                birth_year: i32::MIN,
                ..base()
            },
            today()
        )
        .is_err());
        assert!(estimate(
            &Answers {
                birth_year: 3000,
                ..base()
            },
            today()
        )
        .is_err());
        // Maintenance under the floor: no deficit, maintain.
        let small = Answers {
            sex: Sex::Female,
            birth_year: 1946,
            height_cm: 145.0,
            weight_kg: 45.0,
            aim: Aim::Lose,
            pace_kg_week: 0.5,
            ..base()
        };
        assert_eq!(estimate(&small, today()).unwrap().aim, Aim::Maintain);
        // BMI ≥ 35 warns.
        let big = Answers {
            weight_kg: 120.0,
            ..base()
        };
        assert!(estimate(&big, today())
            .unwrap()
            .warnings
            .iter()
            .any(|w| w.contains("35")));
    }

    #[test]
    fn stored_answers_with_unknown_fields_still_decode() {
        let mut v = serde_json::to_value(base()).unwrap();
        v["from_a_later_version"] = serde_json::json!(1);
        assert!(serde_json::from_value::<Answers>(v).is_ok());
    }

    #[test]
    fn macros_add_up_to_kcal() {
        for a in [
            base(),
            Answers {
                aim: Aim::Lose,
                pace_kg_week: 0.75,
                weight_kg: 95.0,
                ..base()
            },
            Answers {
                sex: Sex::Female,
                aim: Aim::Gain,
                pace_kg_week: 0.25,
                weight_kg: 52.0,
                height_cm: 160.0,
                ..base()
            },
        ] {
            let e = estimate(&a, today()).unwrap();
            let total = 4.0 * e.protein + 4.0 * e.carbs + 9.0 * e.fat;
            // Each macro is rounded to 5 g: at most ±10 kcal off.
            assert!((total - e.kcal).abs() <= 10.0, "{total} vs {}", e.kcal);
            assert!(e.carbs >= MIN_CARBS);
        }
    }
}
