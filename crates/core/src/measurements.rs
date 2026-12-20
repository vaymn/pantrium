//! Body measurements (#186): one entry per day, each measurement optional: circumferences in
//! cm and body fat in % (#192).
//!
//! - logging a day again **completes** its entry: fields not sent are kept, a field sent
//!   replaces the old value, `null` clears it;
//! - an entry always holds at least one measurement (an entry whose last value is cleared is
//!   refused: delete the day instead);
//! - circumferences are informative only; body fat readings give the body fat trend
//!   ([`body_fat_trend`]) that the recomputed goals use ([`crate::goals::recompute`], #193), never
//!   written into the questionnaire's answers by themselves.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{invalid, Error, Result};
use crate::model::{clean_note, nullable};

/// A measurement column: its French label (for messages), plausible range and unit.
pub struct Field {
    pub name: &'static str,
    pub label: &'static str,
    pub min: f64,
    pub max: f64,
    pub unit: &'static str,
}

const fn cm(name: &'static str, label: &'static str) -> Field {
    Field {
        name,
        label,
        min: 10.0,
        max: 300.0,
        unit: "cm",
    }
}

/// Every measurement column, in display order.
pub const FIELDS: [Field; 12] = [
    // Same range as the questionnaire's body fat.
    Field {
        name: "body_fat_pct",
        label: "masse grasse",
        min: 3.0,
        max: 70.0,
        unit: "%",
    },
    cm("neck", "cou"),
    cm("shoulders", "épaules"),
    cm("chest", "poitrine"),
    cm("waist", "tour de taille"),
    cm("hips", "hanches"),
    cm("arm_left", "bras gauche"),
    cm("arm_right", "bras droit"),
    cm("thigh_left", "cuisse gauche"),
    cm("thigh_right", "cuisse droite"),
    cm("calf_left", "mollet gauche"),
    cm("calf_right", "mollet droit"),
];

/// One day's measurements (circumferences in cm, body fat in %); absent ones are `null`.
#[derive(Debug, Clone, Default, Serialize, sqlx::FromRow, PartialEq)]
pub struct Measurement {
    pub day: NaiveDate,
    pub body_fat_pct: Option<f64>,
    pub neck: Option<f64>,
    pub shoulders: Option<f64>,
    pub chest: Option<f64>,
    pub waist: Option<f64>,
    pub hips: Option<f64>,
    pub arm_left: Option<f64>,
    pub arm_right: Option<f64>,
    pub thigh_left: Option<f64>,
    pub thigh_right: Option<f64>,
    pub calf_left: Option<f64>,
    pub calf_right: Option<f64>,
    pub note: Option<String>,
}

impl Measurement {
    /// The values in the order of [`FIELDS`].
    pub fn values(&self) -> [Option<f64>; 12] {
        [
            self.body_fat_pct,
            self.neck,
            self.shoulders,
            self.chest,
            self.waist,
            self.hips,
            self.arm_left,
            self.arm_right,
            self.thigh_left,
            self.thigh_right,
            self.calf_left,
            self.calf_right,
        ]
    }
}

/// Measurements of a day to log. Only the fields given change: absent = kept, `null` = cleared.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewMeasurements {
    /// Day of the measurements, YYYY-MM-DD; defaults to today. Logging the same day again completes its entry.
    #[serde(default)]
    pub day: Option<NaiveDate>,
    /// Body fat in %, as measured (impedance scale, DXA, calipers); never estimate it.
    #[serde(default, deserialize_with = "nullable")]
    pub body_fat_pct: Option<Option<f64>>,
    /// Neck circumference in cm, just below the Adam's apple.
    #[serde(default, deserialize_with = "nullable")]
    pub neck: Option<Option<f64>>,
    /// Shoulder circumference in cm, around both shoulders at their widest.
    #[serde(default, deserialize_with = "nullable")]
    pub shoulders: Option<Option<f64>>,
    /// Chest circumference in cm, at nipple height, after breathing out.
    #[serde(default, deserialize_with = "nullable")]
    pub chest: Option<Option<f64>>,
    /// Waist circumference in cm, at navel height, relaxed, after breathing out (not the body height).
    #[serde(default, deserialize_with = "nullable")]
    pub waist: Option<Option<f64>>,
    /// Hip circumference in cm, around the buttocks at their widest.
    #[serde(default, deserialize_with = "nullable")]
    pub hips: Option<Option<f64>>,
    /// Left upper arm circumference in cm, at its widest, relaxed.
    #[serde(default, deserialize_with = "nullable")]
    pub arm_left: Option<Option<f64>>,
    /// Right upper arm circumference in cm, at its widest, relaxed.
    #[serde(default, deserialize_with = "nullable")]
    pub arm_right: Option<Option<f64>>,
    /// Left thigh circumference in cm, at its widest, just below the buttock.
    #[serde(default, deserialize_with = "nullable")]
    pub thigh_left: Option<Option<f64>>,
    /// Right thigh circumference in cm, at its widest, just below the buttock.
    #[serde(default, deserialize_with = "nullable")]
    pub thigh_right: Option<Option<f64>>,
    /// Left calf circumference in cm, at its widest.
    #[serde(default, deserialize_with = "nullable")]
    pub calf_left: Option<Option<f64>>,
    /// Right calf circumference in cm, at its widest.
    #[serde(default, deserialize_with = "nullable")]
    pub calf_right: Option<Option<f64>>,
    /// e.g. "le matin, à jeun"; empty or null clears it.
    #[serde(default, deserialize_with = "nullable")]
    pub note: Option<Option<String>>,
}

impl NewMeasurements {
    fn values(&self) -> [Option<Option<f64>>; 12] {
        [
            self.body_fat_pct,
            self.neck,
            self.shoulders,
            self.chest,
            self.waist,
            self.hips,
            self.arm_left,
            self.arm_right,
            self.thigh_left,
            self.thigh_right,
            self.calf_left,
            self.calf_right,
        ]
    }
}

/// Rounds a measurement to 0.1 after checking its range.
fn check(f: &Field, v: f64) -> Result<f64> {
    if v.is_finite() && (f.min..=f.max).contains(&v) {
        Ok((v * 10.0).round() / 10.0)
    } else {
        invalid(format!(
            "{} : entre {} et {} {}",
            f.label, f.min, f.max, f.unit
        ))
    }
}

const COLUMNS: &str =
    "day, body_fat_pct, neck, shoulders, chest, waist, hips, arm_left, arm_right, \
    thigh_left, thigh_right, calf_left, calf_right, note";

/// Logs or completes the entry of a day (today by default, never in the future) and returns it.
pub async fn log(
    pool: &PgPool,
    user: Uuid,
    m: NewMeasurements,
    today: NaiveDate,
) -> Result<Measurement> {
    let day = m.day.unwrap_or(today);
    if day > today {
        return invalid("pas de mensurations dans le futur");
    }
    let mut values = Vec::with_capacity(FIELDS.len());
    for (f, v) in FIELDS.iter().zip(m.values()) {
        values.push(match v {
            Some(Some(v)) => Some(Some(check(f, v)?)),
            other => other,
        });
    }
    if values.iter().all(Option::is_none) && m.note.is_none() {
        return invalid("indique au moins une mesure (pour tout effacer, supprime le relevé)");
    }
    // One statement: each column takes the value sent, or keeps its own when absent ($n = set?).
    let (mut cols, mut ins, mut upd) = (Vec::new(), Vec::new(), Vec::new());
    for (i, Field { name, .. }) in FIELDS.iter().enumerate() {
        let (set, val) = (4 + 2 * i, 5 + 2 * i);
        cols.push(*name);
        ins.push(format!("${val}"));
        upd.push(format!(
            "{name} = CASE WHEN ${set} THEN ${val} ELSE measurements.{name} END"
        ));
    }
    let sql = format!(
        "INSERT INTO measurements (user_id, day, note, {cols}) VALUES ($1, $2, $3, {ins})
         ON CONFLICT (user_id, day) DO UPDATE SET {upd},
            note = CASE WHEN ${n} THEN $3 ELSE measurements.note END
         RETURNING {COLUMNS}",
        cols = cols.join(", "),
        ins = ins.join(", "),
        upd = upd.join(", "),
        n = 4 + 2 * FIELDS.len(),
    );
    let mut q = sqlx::query_as::<_, Measurement>(&sql)
        .bind(user)
        .bind(day)
        .bind(clean_note(m.note.clone().flatten()));
    for v in &values {
        q = q.bind(v.is_some()).bind(v.flatten());
    }
    q = q.bind(m.note.is_some());
    let mut tx = pool.begin().await?;
    let saved = q.fetch_one(&mut *tx).await?;
    // No measurement left (a new day with only a note or nulls, or the last value cleared):
    // refused, the transaction is dropped and the entry stays as it was.
    if saved.values().iter().all(Option::is_none) {
        return invalid("indique au moins une mesure (pour tout effacer, supprime le relevé)");
    }
    tx.commit().await?;
    // A new body fat trend may move the goals (when automatic adjustments are on).
    if saved.body_fat_pct.is_some() {
        crate::goals::auto::after_write(pool, user, today).await;
    }
    Ok(saved)
}

/// Entries between two days (inclusive), oldest first.
pub async fn list(
    pool: &PgPool,
    user: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<Measurement>> {
    if to < from {
        return invalid("`to` must not be before `from`");
    }
    Ok(sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM measurements WHERE user_id = $1 AND day BETWEEN $2 AND $3 ORDER BY day"
    ))
    .bind(user)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?)
}

/// Days of body fat readings averaged into its trend (#193), and how many readings it needs.
pub const FAT_TREND_DAYS: i64 = 28;
pub const FAT_TREND_MIN: i64 = 2;

/// Mean body fat of the readings of the last 28 days up to `today`, in % (rounded to 0.1), when
/// there are at least 2: one impedance reading varies by several points.
pub async fn body_fat_trend(pool: &PgPool, user: Uuid, today: NaiveDate) -> Result<Option<f64>> {
    let (n, mean): (i64, Option<f64>) = sqlx::query_as(
        "SELECT count(body_fat_pct), avg(body_fat_pct) FROM measurements
         WHERE user_id = $1 AND day BETWEEN $2 AND $3",
    )
    .bind(user)
    .bind(today - chrono::Duration::days(FAT_TREND_DAYS - 1))
    .bind(today)
    .fetch_one(pool)
    .await?;
    Ok(mean
        .filter(|_| n >= FAT_TREND_MIN)
        .map(|m| (m * 10.0).round() / 10.0))
}

pub async fn delete(pool: &PgPool, user: Uuid, day: NaiveDate) -> Result<()> {
    let r = sqlx::query("DELETE FROM measurements WHERE user_id = $1 AND day = $2")
        .bind(user)
        .bind(day)
        .execute(pool)
        .await?;
    if r.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    Ok(())
}

/// How a measurement moved over a list of entries: its first and last values.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Change {
    pub first_day: NaiveDate,
    pub first: f64,
    pub last_day: NaiveDate,
    pub last: f64,
    /// `last − first`, in the measurement's unit (cm, or points for body fat; negative = smaller).
    pub change: f64,
}

/// For each measurement present in `entries` (oldest first), its first and last values.
pub fn changes(entries: &[Measurement]) -> BTreeMap<&'static str, Change> {
    let mut out = BTreeMap::new();
    for (i, Field { name, .. }) in FIELDS.iter().enumerate() {
        let mut seen = entries
            .iter()
            .filter_map(|e| e.values()[i].map(|v| (e.day, v)));
        let Some((first_day, first)) = seen.next() else {
            continue;
        };
        let (last_day, last) = seen.next_back().unwrap_or((first_day, first));
        out.insert(
            *name,
            Change {
                first_day,
                first,
                last_day,
                last,
                change: ((last - first) * 10.0).round() / 10.0,
            },
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(day: u32, waist: Option<f64>, hips: Option<f64>) -> Measurement {
        Measurement {
            day: NaiveDate::from_ymd_opt(2026, 1, day).unwrap(),
            waist,
            hips,
            ..Default::default()
        }
    }

    #[test]
    fn changes_skip_missing_values() {
        let c = changes(&[
            entry(1, Some(90.0), None),
            entry(5, None, Some(100.0)),
            entry(9, Some(88.4), None),
        ]);
        assert_eq!(c.len(), 2);
        assert_eq!(c["waist"].change, -1.6);
        assert_eq!(c["waist"].last_day.to_string(), "2026-01-09");
        assert_eq!(c["hips"].change, 0.0);
        assert!(!c.contains_key("neck"));
    }

    #[test]
    fn range_and_rounding() {
        let (fat, neck) = (&FIELDS[0], &FIELDS[1]);
        assert_eq!(check(neck, 38.26).unwrap(), 38.3);
        assert!(check(neck, 9.9).is_err());
        assert!(check(neck, 300.1).is_err());
        assert!(check(neck, f64::NAN).is_err());
        assert_eq!(check(fat, 21.44).unwrap(), 21.4);
        assert!(check(fat, 2.9).is_err());
        assert!(
            matches!(check(fat, 71.0), Err(Error::Validation(m)) if m == "masse grasse : entre 3 et 70 %")
        );
    }
}
