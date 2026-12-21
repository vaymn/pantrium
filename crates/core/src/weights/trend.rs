//! The 7-day trend and the slope of the weigh-ins. Pure (no database), unit-tested here.

use super::{Weight, WeightPoint};

pub const TREND_DAYS: i64 = 7;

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

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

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
