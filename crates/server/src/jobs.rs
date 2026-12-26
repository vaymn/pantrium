//! Scheduled jobs, started by the server only (not by the router, the commands or the stdio MCP).
//!
//! Each job is a function of `pantrium-core` that decides from the dates in the database, so a run
//! missed while the server was down is caught up by the one at startup, and two runs at once (two
//! servers on one database) are harmless. To add a job: one more [`schedule`] call in [`start`].

use std::future::Future;

use pantrium_core::{auth, Error};
use sqlx::PgPool;
use tokio_cron_scheduler::{Job, JobScheduler, JobSchedulerError};

/// `sec min hour day month weekday`, in UTC. For a job at a fixed local hour, beware that the
/// library freezes the UTC offset when the job is created: it would drift at the next DST change.
const HOURLY: &str = "0 0 * * * *";

/// Runs every job once, then on its schedule until the process ends.
pub async fn start(pool: PgPool) -> Result<JobScheduler, JobSchedulerError> {
    let scheduler = JobScheduler::new().await?;
    schedule(&scheduler, "purge expired sessions", HOURLY, move || {
        let pool = pool.clone();
        async move { auth::purge_sessions(&pool).await }
    })
    .await?;
    scheduler.start().await?;
    Ok(scheduler)
}

/// Runs `job` now, in the background, then at every `cron` time. Every run is its own Tokio task:
/// one that fails, or even panics, stops neither the other jobs nor its own next runs.
async fn schedule<F, Fut>(
    scheduler: &JobScheduler,
    name: &'static str,
    cron: &str,
    job: F,
) -> Result<(), JobSchedulerError>
where
    F: Fn() -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<u64, Error>> + Send + 'static,
{
    let first = run(name, job());
    scheduler
        .add(Job::new_async(cron, move |_, _| {
            Box::pin(run(name, job()))
        })?)
        .await?;
    tokio::spawn(first);
    Ok(())
}

/// One run, logged: `job` returns the number of rows it handled.
async fn run(name: &'static str, job: impl Future<Output = Result<u64, Error>>) {
    match job.await {
        Ok(0) => tracing::debug!("job \"{name}\": nothing to do"),
        Ok(n) => tracing::info!("job \"{name}\": {n} done"),
        Err(e) => tracing::error!("job \"{name}\" failed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    use super::*;

    const EVERY_SECOND: &str = "* * * * * *";

    async fn eventually<Fut: Future<Output = bool>>(what: &str, check: impl Fn() -> Fut) {
        for _ in 0..200 {
            if check().await {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("timed out: {what}");
    }

    #[tokio::test]
    async fn a_failing_job_stops_neither_the_others_nor_its_next_runs() {
        let scheduler = JobScheduler::new().await.unwrap();
        let counters: [Arc<AtomicU32>; 3] = Default::default();
        let [failing, panicking, working] = counters.clone();
        schedule(&scheduler, "failing", EVERY_SECOND, move || {
            failing.fetch_add(1, Ordering::SeqCst);
            async { Err(Error::NotFound) }
        })
        .await
        .unwrap();
        schedule(&scheduler, "panicking", EVERY_SECOND, move || {
            let n = panicking.clone();
            async move {
                n.fetch_add(1, Ordering::SeqCst);
                panic!("on purpose")
            }
        })
        .await
        .unwrap();
        schedule(&scheduler, "working", EVERY_SECOND, move || {
            working.fetch_add(1, Ordering::SeqCst);
            async { Ok(1) }
        })
        .await
        .unwrap();
        scheduler.start().await.unwrap();
        // The run at startup, then at least two scheduled ones, for each job.
        eventually("three runs of each job", || async {
            counters.iter().all(|n| n.load(Ordering::SeqCst) >= 3)
        })
        .await;
    }

    #[tokio::test]
    async fn hourly_is_on_the_hour() {
        let mut scheduler = JobScheduler::new().await.unwrap();
        let job = Job::new_async(HOURLY, |_, _| Box::pin(async {})).unwrap();
        let id = scheduler.add(job).await.unwrap();
        let next = scheduler.next_tick_for_job(id).await.unwrap().unwrap();
        assert_eq!(next.timestamp() % 3600, 0);
        assert!((next - chrono::Utc::now()).num_seconds() <= 3600);
    }

    #[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
    async fn expired_sessions_are_purged_at_startup(pool: PgPool) {
        let user = auth::set_password(&pool, "moi@exemple.fr", "un mot de passe")
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO sessions (token_hash, user_id, expires_at) VALUES ('old', $1, now() - interval '1 day')",
        )
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
        let _scheduler = start(pool.clone()).await.unwrap();
        eventually("the expired session is gone", || async {
            let left: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
                .fetch_one(&pool)
                .await
                .unwrap();
            left == 0
        })
        .await;
    }
}
