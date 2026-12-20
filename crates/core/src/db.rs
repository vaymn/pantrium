//! Small query helpers shared by the per-user entities (`table` and `cols` are constants of
//! the calling module, never user input).

use sqlx::postgres::PgRow;
use sqlx::{FromRow, PgExecutor};
use uuid::Uuid;

use crate::error::{Error, Result};

/// Whether to lock the row (`FOR UPDATE`) for the rest of the transaction.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lock {
    No,
    /// `FOR SHARE`: others may read the row, not change it.
    ForShare,
    ForUpdate,
}

impl Lock {
    /// The clause to append to the `SELECT`.
    pub(crate) fn sql(self) -> &'static str {
        match self {
            Lock::No => "",
            Lock::ForShare => " FOR SHARE",
            Lock::ForUpdate => " FOR UPDATE",
        }
    }
}

/// One row of the user's `table` by id, or `NotFound`.
pub(crate) async fn fetch_owned<T>(
    db: impl PgExecutor<'_>,
    table: &str,
    cols: &str,
    user: Uuid,
    id: Uuid,
    lock: Lock,
) -> Result<T>
where
    T: for<'r> FromRow<'r, PgRow> + Send + Unpin,
{
    let q = format!(
        "SELECT {cols} FROM {table} WHERE user_id = $1 AND id = $2{}",
        lock.sql()
    );
    sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(Error::NotFound)
}

/// Deletes one row of the user's `table` by id; `NotFound` when there is none.
pub(crate) async fn delete_owned(
    db: impl PgExecutor<'_>,
    table: &str,
    user: Uuid,
    id: Uuid,
) -> Result<()> {
    let q = format!("DELETE FROM {table} WHERE user_id = $1 AND id = $2");
    let r = sqlx::query(&q).bind(user).bind(id).execute(db).await?;
    if r.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    Ok(())
}
