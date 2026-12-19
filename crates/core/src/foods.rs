//! Reference foods: the Anses Ciqual table, shared by every user and read-only.
//!
//! The data ships in the binary (`crates/core/data/ciqual.tsv`, produced by `tools/ciqual-convert.py`) and is
//! loaded into `foods` at startup by [`sync`], only when the file changed. Values are kept as
//! Ciqual writes them in the file ("traces", "< 0,5", "-") and parsed here, so the rules are tested.

use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::PgPool;

use crate::own_foods::normalize_name;
use crate::Result;

/// The data file embedded at build time.
pub const DATA: &str = include_str!("../data/ciqual.tsv");

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
pub struct Food {
    /// Ciqual code.
    pub id: i32,
    pub name: String,
    #[sqlx(rename = "food_group")]
    pub group: String,
    /// Per 100 g.
    pub kcal: f64,
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
    /// A value was missing in Ciqual (counted as 0; kcal then computed from the macros).
    pub incomplete: bool,
}

/// The parsed data file.
#[derive(Debug, Default)]
pub struct Table {
    /// Attribution, e.g. "Anses, Table Ciqual 2025"; `None` when the file is empty.
    pub label: Option<String>,
    pub foods: Vec<Food>,
}

/// A Ciqual value: `None` when missing ("-", empty). "traces" and "< x" (below the detection
/// limit) count as 0. Decimal comma accepted.
pub fn parse_value(raw: &str) -> std::result::Result<Option<f64>, String> {
    let s = raw.trim();
    if s.is_empty() || s == "-" {
        return Ok(None);
    }
    if s.eq_ignore_ascii_case("traces") || s.starts_with('<') {
        return Ok(Some(0.0));
    }
    let v: f64 = s
        .replace(',', ".")
        .parse()
        .map_err(|_| format!("not a number: {raw:?}"))?;
    if !v.is_finite() || v < 0.0 {
        return Err(format!("not a valid amount: {raw:?}"));
    }
    Ok(Some(v))
}

/// Parses the data file: `# source: <label>` first, `#` comments, then one food per line:
/// code, name, group, kcal, protein, carbs, fat (per 100 g), tab-separated.
pub fn parse(data: &str) -> std::result::Result<Table, String> {
    let mut t = Table::default();
    for (n, line) in data.lines().enumerate() {
        let at = |e: String| format!("line {}: {e}", n + 1);
        if let Some(label) = line.strip_prefix("# source:") {
            let label = label.trim();
            t.label = (!label.is_empty()).then(|| label.to_string());
            continue;
        }
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 7 {
            return Err(at(format!("{} fields, 7 expected", f.len())));
        }
        let id: i32 = f[0]
            .trim()
            .parse()
            .map_err(|_| at(format!("bad code {:?}", f[0])))?;
        let name = f[1].trim();
        if name.is_empty() {
            return Err(at("empty name".into()));
        }
        let [kcal, protein, carbs, fat] = [f[3], f[4], f[5], f[6]].map(parse_value);
        let (kcal, protein, carbs, fat) = (
            kcal.map_err(at)?,
            protein.map_err(at)?,
            carbs.map_err(at)?,
            fat.map_err(at)?,
        );
        let incomplete = [kcal, protein, carbs, fat].iter().any(Option::is_none);
        let (protein, carbs, fat) = (
            protein.unwrap_or(0.0),
            carbs.unwrap_or(0.0),
            fat.unwrap_or(0.0),
        );
        t.foods.push(Food {
            id,
            name: name.to_string(),
            group: f[2].trim().to_string(),
            kcal: kcal.unwrap_or(4.0 * protein + 4.0 * carbs + 9.0 * fat),
            protein,
            carbs,
            fat,
            incomplete,
        });
    }
    Ok(t)
}

/// Loads `data` into `foods` unless it is already the loaded file. Foods gone from the file are
/// deleted (recipe lines copied from them keep their values and lose the link), but a file that
/// would remove more than a fifth of the loaded foods (empty, truncated, or an older binary) is
/// refused and the current data kept. Safe to run from several processes at once.
pub async fn load(pool: &PgPool, data: &str) -> anyhow::Result<bool> {
    let digest = hex(&Sha256::digest(data.as_bytes()));
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('pantrium.foods'))")
        .execute(&mut *tx)
        .await?;
    let current: Option<String> = sqlx::query_scalar("SELECT digest FROM food_source")
        .fetch_optional(&mut *tx)
        .await?;
    if current.as_deref() == Some(digest.as_str()) {
        return Ok(false);
    }
    let table = parse(data).map_err(|e| anyhow::anyhow!("food data: {e}"))?;
    let ids: Vec<i32> = table.foods.iter().map(|f| f.id).collect();
    let (loaded, removed): (i64, i64) =
        sqlx::query_as("SELECT count(*), count(*) FILTER (WHERE id <> ALL($1)) FROM foods")
            .bind(&ids)
            .fetch_one(&mut *tx)
            .await?;
    if removed * 5 > loaded {
        eprintln!(
            "reference foods: the embedded file would remove {removed} of {loaded} foods; kept the loaded data"
        );
        return Ok(false);
    }
    sqlx::query("DELETE FROM foods WHERE id <> ALL($1)")
        .bind(&ids)
        .execute(&mut *tx)
        .await?;
    for f in &table.foods {
        sqlx::query(
            "INSERT INTO foods (id, name, name_key, food_group, kcal, protein, carbs, fat, incomplete)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (id) DO UPDATE SET name = $2, name_key = $3, food_group = $4, kcal = $5,
               protein = $6, carbs = $7, fat = $8, incomplete = $9",
        )
        .bind(f.id)
        .bind(&f.name)
        .bind(normalize_name(&f.name))
        .bind(&f.group)
        .bind(f.kcal)
        .bind(f.protein)
        .bind(f.carbs)
        .bind(f.fat)
        .bind(f.incomplete)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "INSERT INTO food_source (label, digest) VALUES ($1, $2)
         ON CONFLICT (singleton) DO UPDATE SET label = $1, digest = $2, loaded_at = now()",
    )
    .bind(&table.label)
    .bind(&digest)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

/// Loads the embedded data file (at startup). True when it was (re)loaded.
pub async fn sync(pool: &PgPool) -> anyhow::Result<bool> {
    load(pool, DATA).await
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Attribution of the loaded data ("Anses, Table Ciqual 2025"), `None` when no data is loaded.
pub async fn source(pool: &PgPool) -> Result<Option<String>> {
    Ok(
        sqlx::query_scalar::<_, Option<String>>("SELECT label FROM food_source")
            .fetch_optional(pool)
            .await?
            .flatten(),
    )
}

const COLS: &str = "id, name, food_group, kcal, protein, carbs, fat, incomplete";

/// Escapes LIKE wildcards.
fn like_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// Search by name, ignoring case and accents: every word must appear. Names starting with the
/// query come first, then shorter names. Fewer than 2 characters: nothing.
pub async fn search(pool: &PgPool, query: &str, limit: i64) -> Result<Vec<Food>> {
    let key = normalize_name(query);
    if key.chars().count() < 2 {
        return Ok(vec![]);
    }
    let patterns: Vec<String> = key
        .split(' ')
        .map(|w| format!("%{}%", like_escape(w)))
        .collect();
    let q = format!(
        "SELECT {COLS} FROM foods WHERE name_key LIKE ALL($1)
         ORDER BY name_key LIKE $2 DESC, length(name), name LIMIT $3"
    );
    Ok(sqlx::query_as(&q)
        .bind(&patterns)
        .bind(format!("{}%", like_escape(&key)))
        .bind(limit.clamp(1, 50))
        .fetch_all(pool)
        .await?)
}

pub async fn get(db: impl sqlx::PgExecutor<'_>, id: i32) -> Result<Food> {
    let q = format!("SELECT {COLS} FROM foods WHERE id = $1");
    sqlx::query_as(&q)
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(crate::Error::NotFound)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        assert_eq!(parse_value("12,5"), Ok(Some(12.5)));
        assert_eq!(parse_value(" 3 "), Ok(Some(3.0)));
        assert_eq!(parse_value("traces"), Ok(Some(0.0)));
        assert_eq!(parse_value("< 0,5"), Ok(Some(0.0)));
        assert_eq!(parse_value("-"), Ok(None));
        assert_eq!(parse_value(""), Ok(None));
        assert!(parse_value("abc").is_err());
        assert!(parse_value("-3").is_err());
    }

    #[test]
    fn file() {
        let t = parse(
            "# source: Anses, Table Ciqual 2025\n# header\n\
             1\tRiz, cuit\tcéréales\t130\t2,7\t28\t0,3\n\
             2\tSel\tdivers\t-\ttraces\t-\t< 0,1\n",
        )
        .unwrap();
        assert_eq!(t.label.as_deref(), Some("Anses, Table Ciqual 2025"));
        assert_eq!(t.foods.len(), 2);
        assert_eq!(t.foods[0].protein, 2.7);
        assert!(!t.foods[0].incomplete);
        let sel = &t.foods[1];
        assert!(sel.incomplete);
        assert_eq!(
            (sel.kcal, sel.protein, sel.carbs, sel.fat),
            (0.0, 0.0, 0.0, 0.0)
        );
        let missing_kcal = parse("3\tX\tg\t-\t10\t10\t10\n").unwrap();
        assert_eq!(missing_kcal.foods[0].kcal, 170.0);
        assert!(parse("1\tX\tg\t1\t2\n").is_err());
        assert!(parse("# source: \n").unwrap().label.is_none());
    }

    #[test]
    fn embedded_file_parses() {
        let t = parse(DATA).unwrap();
        // Data and attribution go together.
        assert_eq!(t.foods.is_empty(), t.label.is_none());
    }
}
