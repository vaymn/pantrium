//! The computations on weigh-ins: 7-day trend, weight slope and the observed expenditure with
//! its proposal. Pure (no database), so every rule is unit-tested here.

use chrono::NaiveDate;
use schemars::JsonSchema;
use serde::Serialize;

use super::{Weight, WeightPoint};
use crate::profile::{self, KCAL_PER_KG};
use crate::summary::DayTotal;

pub const TREND_DAYS: i64 = 7;
/// Days between the first and the last weigh-in before an observed expenditure is given.
pub const MIN_SPAN_DAYS: i64 = 14;
/// The window looked at for the observed expenditure.
pub const WINDOW_DAYS: i64 = 28;
pub const MIN_WEIGH_INS: usize = 4;
/// Share of the days of the span with meals logged.
pub const MIN_LOGGED_SHARE: f64 = 0.7;
/// Gap (kcal/day) between observed and estimated beyond which an adjustment is proposed.
pub const PROPOSE_GAP_KCAL: f64 = 100.0;
/// Smallest kcal change worth proposing goals recomputed from the trends (#193).
pub const UPDATE_MIN_KCAL: f64 = 50.0;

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

/// A value of the answers before and after the update.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema, PartialEq)]
pub struct Delta {
    pub before: Option<f64>,
    pub after: f64,
}

/// Goals recomputed from the saved answers with the latest trends (#193): weight and body fat.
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
    /// Mean body fat of the readings of the last 28 days (at least 2), in %.
    pub body_fat_trend: Option<f64>,
    /// A new personal adjustment, from the observed expenditure (with the trends).
    pub proposal: Option<Proposal>,
    /// Goals recomputed with the trends of weight and body fat, when they move the kcal goal by
    /// 50 or more. Never both: `proposal`, which also uses the trends, wins.
    pub update: Option<GoalUpdate>,
}

/// What the observed expenditure is computed from, loaded by [`super::expenditure`].
pub struct Observation<'a> {
    /// Weigh-ins of the window, sorted by day.
    pub weigh_ins: &'a [Weight],
    /// Per-day totals between the first and the last weigh-in (empty without weigh-ins).
    pub days: &'a [DayTotal],
    /// Latest 7-day trend, in kg.
    pub trend_kg: Option<f64>,
    /// Saved questionnaire answers.
    pub answers: Option<profile::Answers>,
    /// Mean body fat of recent readings (see [`crate::measurements::body_fat_trend`]), in %.
    pub body_fat_trend: Option<f64>,
    /// Current kcal goal.
    pub goal_kcal: f64,
    /// The usual sport is in the goal (then logged sport is not added to the expected expenditure).
    pub sport_in_goal: bool,
    pub today: NaiveDate,
}

/// Observed vs estimated expenditure, and a proposal if they differ. Pure: no database.
pub fn observe(o: Observation) -> Expenditure {
    let ws = o.weigh_ins;
    let trend_kg = o.trend_kg;
    let answers = o.answers;
    let today = o.today;
    let profile_weight_kg = answers.as_ref().map(|a| a.weight_kg);
    let update = answers
        .as_ref()
        .and_then(|a| goal_update(a, trend_kg, o.body_fat_trend, o.goal_kcal, today));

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
        body_fat_trend: o.body_fat_trend,
        proposal: None,
        update,
    };
    let (Some(from), Some(to)) = (e.from, e.to) else {
        e.missing = Some(format!("Pèse-toi régulièrement : il faut au moins {MIN_SPAN_DAYS} jours entre la première et la dernière pesée."));
        return e;
    };
    e.span_days = (to - from).num_days();
    let logged: Vec<_> = o.days.iter().filter(|d| d.kcal > 0.0).collect();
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
        return e;
    }
    e.ready = true;
    let intake = logged.iter().map(|d| d.kcal).sum::<f64>() / logged.len() as f64;
    let slope = slope(ws).unwrap_or(0.0);
    let observed = intake - slope * KCAL_PER_KG;
    // Logged sessions spend their whole (estimated) kcal; the questionnaire's maintenance leaves
    // sport out unless the user's usual sport is in the goal.
    e.sport = (logged.iter().map(|d| d.burned).sum::<f64>() / logged.len() as f64).round();
    e.intake = Some(intake.round());
    e.slope_kg_week = Some((slope * 7.0 * 100.0).round() / 100.0);
    e.observed = Some(observed.round());

    let Some(answers) = answers else { return e };
    let current = with_trends(&answers, trend_kg, o.body_fat_trend);
    // Answers the questionnaire would now refuse (e.g. a weight out of its range): the observed
    // expenditure stays, without comparison.
    let Ok(est) = profile::estimate(&current, today) else {
        return e;
    };
    let expected = est.maintenance + if o.sport_in_goal { 0.0 } else { e.sport };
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
                // Its answers carry the trends too: applying both would count them twice.
                e.update = None;
            }
        }
    }
    e
}

/// The saved answers with the latest trends: weight, and body fat when readings give one.
fn with_trends(a: &profile::Answers, trend_kg: Option<f64>, fat: Option<f64>) -> profile::Answers {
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
fn goal_update(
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

    // ---- observe ----

    use crate::profile::{Aim, Answers, Body, Sex, Walking, Work};

    fn answers() -> Answers {
        Answers {
            sex: Sex::Male,
            birth_year: 1996,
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

    fn today() -> NaiveDate {
        d(27)
    }

    /// Maintenance the questionnaire gives for `a` (at 80 kg).
    fn maintenance(a: &Answers) -> f64 {
        profile::estimate(a, today()).unwrap().maintenance
    }

    /// A weigh-in at 80 kg every 2 days over days 0..=span (flat weight: observed = intake).
    fn flat(span: i64) -> Vec<Weight> {
        (0..=span).step_by(2).map(|n| w(n, 80.0)).collect()
    }

    /// Day totals over days 0..=span: `kcal` (and `burned`) on the first `logged` days, 0 after.
    fn days(span: i64, logged: i64, kcal: f64, burned: f64) -> Vec<DayTotal> {
        (0..=span)
            .map(|n| {
                let on = n < logged;
                DayTotal {
                    day: d(n),
                    kcal: if on { kcal } else { 0.0 },
                    protein: 0.0,
                    carbs: 0.0,
                    fat: 0.0,
                    burned: if on { burned } else { 0.0 },
                    activity_count: 0,
                    goal_kcal: 0.0,
                    goal_protein: 0.0,
                    goal_carbs: 0.0,
                    goal_fat: 0.0,
                }
            })
            .collect()
    }

    fn obs<'a>(ws: &'a [Weight], ds: &'a [DayTotal], a: Option<Answers>) -> Observation<'a> {
        Observation {
            weigh_ins: ws,
            days: ds,
            trend_kg: ws.last().map(|w| w.kg),
            answers: a,
            body_fat_trend: None,
            goal_kcal: 2200.0,
            sport_in_goal: false,
            today: today(),
        }
    }

    #[test]
    fn not_ready_says_what_is_missing() {
        let e = observe(obs(&[], &[], None));
        assert!(!e.ready && e.from.is_none());
        assert!(e.missing.unwrap().contains("au moins 14 jours"));

        // 12 days between the first and last weigh-in.
        let (ws, ds) = (flat(12), days(12, 13, 2500.0, 0.0));
        let e = observe(obs(&ws, &ds, None));
        assert_eq!(e.span_days, 12);
        assert!(
            e.missing.as_deref().unwrap().starts_with("Encore 2 jours"),
            "{e:?}"
        );

        // 14 days but only 3 weigh-ins.
        let ws = [w(0, 80.0), w(7, 80.0), w(14, 80.0)];
        let ds = days(14, 15, 2500.0, 0.0);
        let e = observe(obs(&ws, &ds, None));
        assert_eq!(e.missing.unwrap(), "Au moins 4 pesées sont nécessaires.");

        // 15 days, 70 % = 11 needed, 10 logged.
        let (ws, ds) = (flat(14), days(14, 10, 2500.0, 0.0));
        let e = observe(obs(&ws, &ds, None));
        assert!(!e.ready && e.observed.is_none());
        assert!(
            e.missing
                .as_deref()
                .unwrap()
                .starts_with("Repas notés 10 jours sur 15"),
            "{e:?}"
        );
        // 11 logged: ready, empty days left out of the average.
        let ds = days(14, 11, 2500.0, 0.0);
        let e = observe(obs(&ws, &ds, None));
        assert!(e.ready && e.missing.is_none());
        assert_eq!((e.logged_days, e.intake), (11, Some(2500.0)));
    }

    #[test]
    fn observed_is_intake_minus_the_weight_change() {
        // −0.5 kg per week over 21 days.
        let ws: Vec<Weight> = (0..=21)
            .map(|n| w(n, 80.0 - n as f64 * 0.5 / 7.0))
            .collect();
        let ds = days(21, 22, 2000.0, 0.0);
        let e = observe(obs(&ws, &ds, None));
        assert_eq!(e.slope_kg_week, Some(-0.5));
        // 2000 + 0.5 × 7700 / 7
        assert_eq!(e.observed, Some(2550.0));
        // Without answers: no comparison, no proposal.
        assert_eq!((e.expected, e.gap, e.proposal), (None, None, None));
    }

    #[test]
    fn proposes_one_step_when_the_gap_is_large() {
        let a = answers();
        let m = maintenance(&a);
        let ws = flat(20);

        // Eats 400 kcal/day over maintenance without gaining: expenditure underestimated.
        let ds = days(20, 21, m + 400.0, 0.0);
        let e = observe(obs(&ws, &ds, Some(a.clone())));
        assert_eq!(e.gap, Some(400.0));
        let p = e.proposal.expect("a proposal");
        assert_eq!(p.adjust_pct, 5);
        assert_eq!(p.answers.adjust_pct, 5);
        assert!(p.estimate.maintenance > m);

        // Overestimated: one step down.
        let ds = days(20, 21, m - 400.0, 0.0);
        let e = observe(obs(&ws, &ds, Some(a.clone())));
        assert_eq!(e.proposal.unwrap().adjust_pct, -5);

        // Already at +20 %: nothing further to propose.
        let top = Answers {
            adjust_pct: 20,
            ..a.clone()
        };
        let ds = days(20, 21, maintenance(&top) + 400.0, 0.0);
        let e = observe(obs(&ws, &ds, Some(top)));
        assert_eq!(e.gap, Some(400.0));
        assert!(e.proposal.is_none());
    }

    #[test]
    fn no_proposal_for_a_small_gap() {
        let a = answers();
        let ws = flat(20);
        let ds = days(20, 21, maintenance(&a) + 90.0, 0.0);
        let e = observe(obs(&ws, &ds, Some(a)));
        assert_eq!(e.gap, Some(90.0));
        assert!(e.proposal.is_none());
    }

    #[test]
    fn logged_sport_counts_unless_it_is_in_the_goal() {
        let a = answers();
        let m = maintenance(&a);
        let ws = flat(20);
        let ds = days(20, 21, m + 300.0, 300.0);
        let e = observe(obs(&ws, &ds, Some(a.clone())));
        assert_eq!(
            (e.sport, e.expected, e.gap),
            (300.0, Some(m.round() + 300.0), Some(0.0))
        );
        assert!(e.proposal.is_none());
        let e = observe(Observation {
            sport_in_goal: true,
            ..obs(&ws, &ds, Some(a))
        });
        assert_eq!((e.expected, e.gap), (Some(m.round()), Some(300.0)));
    }

    #[test]
    fn goals_follow_the_trends_when_they_move_the_goal() {
        // Meals on 5 days only: no observed expenditure, so no adjustment proposal in the way
        // (the update needs neither).
        let ws = flat(20);
        let ds = days(20, 5, 2500.0, 0.0);
        let base = answers();
        // The current goal is the one the saved answers gave.
        let at = |a: Answers, fat: Option<f64>| {
            let goal = profile::estimate(&a, today()).unwrap().kcal;
            observe(Observation {
                body_fat_trend: fat,
                goal_kcal: goal,
                ..obs(&ws, &ds, Some(a))
            })
        };
        // Same weight as the trend, no body fat reading: nothing.
        let same = Answers {
            weight_kg: ws.last().unwrap().kg,
            ..base.clone()
        };
        assert!(at(same.clone(), None).update.is_none());
        // 0.5 kg off: under 50 kcal, nothing.
        let near = Answers {
            weight_kg: same.weight_kg + 0.5,
            ..base.clone()
        };
        assert!(at(near, None).update.is_none());
        // 5 kg off: the goal moves, with the trend weight.
        let far = Answers {
            weight_kg: same.weight_kg + 5.0,
            ..base.clone()
        };
        let u = at(far.clone(), None).update.expect("update");
        assert!(u.kcal_change <= -UPDATE_MIN_KCAL, "{u:?}");
        assert_eq!(u.answers.weight_kg, same.weight_kg);
        assert_eq!(u.weight_kg.unwrap().before, Some(far.weight_kg));
        assert!(u.body_fat_pct.is_none());
        // A body fat trend far from the answers (none given): used, Cunningham comes in.
        let e = at(same.clone(), Some(12.0));
        assert!(!e.ready && e.proposal.is_none());
        let u = e.update.expect("update");
        assert_eq!(u.answers.body_fat_pct, Some(12.0));
        assert_eq!(
            u.body_fat_pct,
            Some(Delta {
                before: None,
                after: 12.0
            })
        );
        assert!(u.weight_kg.is_none());

        // Goals set by hand 300 kcal above the estimate: a 0.5 kg trend change is not enough.
        let goal = profile::estimate(&near_answers(&same), today())
            .unwrap()
            .kcal
            + 300.0;
        let e = observe(Observation {
            goal_kcal: goal,
            ..obs(&ws, &ds, Some(near_answers(&same)))
        });
        assert!(e.update.is_none(), "{:?}", e.update);
    }

    fn near_answers(a: &Answers) -> Answers {
        Answers {
            weight_kg: a.weight_kg + 0.5,
            ..a.clone()
        }
    }

    #[test]
    fn the_adjustment_proposal_wins_over_the_update() {
        // Eating 3500 kcal at a steady weight: a +5 % step is proposed; with the answers 5 kg
        // off, the update would apply too, but the proposal already carries the trend weight.
        let ws = flat(20);
        let ds = days(20, 21, 3500.0, 0.0);
        let far = Answers {
            weight_kg: ws.last().unwrap().kg + 5.0,
            ..answers()
        };
        let goal = profile::estimate(&far, today()).unwrap().kcal;
        let e = observe(Observation {
            goal_kcal: goal,
            ..obs(&ws, &ds, Some(far))
        });
        let p = e.proposal.expect("proposal");
        assert_eq!(p.answers.weight_kg, ws.last().unwrap().kg);
        assert!(e.update.is_none());
    }
}
