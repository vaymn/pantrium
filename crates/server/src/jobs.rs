//! Scheduled jobs, started by the server only (not by the router, the commands or the stdio MCP).
//!
//! Each job is a function of `pantrium-core` that decides from the dates in the database, so a run
//! missed while the server was down is caught up by the one at startup, and two runs at once (two
//! servers on one database) are harmless. To add a job: one more [`schedule`] call in [`start`].

use std::future::Future;
use std::sync::Arc;

use pantrium_core::{auth, dishes, Error};
use sqlx::PgPool;
use tokio_cron_scheduler::{Job, JobScheduler, JobSchedulerError};

/// `sec min hour day month weekday`, in UTC. For a job at a fixed local hour, beware that the
/// library freezes the UTC offset when the job is created: it would drift at the next DST change.
const HOURLY: &str = "0 0 * * * *";

/// Runs every job once, then on its schedule until the process ends: the scheduler's own tasks
/// keep it alive, there is no handle to hold.
pub async fn start(pool: PgPool) -> Result<(), JobSchedulerError> {
    let scheduler = JobScheduler::new().await?;
    let db = pool.clone();
    schedule(&scheduler, "purge expired sessions", HOURLY, move || {
        let pool = db.clone();
        async move { auth::purge_sessions(&pool).await }
    })
    .await?;
    schedule(&scheduler, "delete emptied dishes", HOURLY, move || {
        let pool = pool.clone();
        async move { dishes::delete_emptied(&pool).await }
    })
    .await?;
    scheduler.start().await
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
    // `job` is called inside the spawned future, not before: a panic in its synchronous part would
    // otherwise stop the server at startup, or poison the library's lock and end the schedule.
    let job = Arc::new(job);
    let once = move || {
        let job = job.clone();
        async move { run(name, job()).await }
    };
    tokio::spawn(once());
    scheduler
        .add(Job::new_async(cron, move |_, _| Box::pin(once()))?)
        .await?;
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
        let counters: [Arc<AtomicU32>; 4] = Default::default();
        let [failing, panicking, panicking_early, working] = counters.clone();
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
        // Before returning its future.
        schedule(
            &scheduler,
            "panicking early",
            EVERY_SECOND,
            move || -> std::future::Ready<Result<u64, Error>> {
                panicking_early.fetch_add(1, Ordering::SeqCst);
                panic!("on purpose")
            },
        )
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
    async fn a_failure_is_logged_with_the_job_name() {
        #[derive(Clone, Default)]
        struct Log(Arc<std::sync::Mutex<Vec<u8>>>);
        impl std::io::Write for Log {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let log = Log::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        // This thread only: `run` is awaited here, on the test's single-threaded runtime.
        let guard = tracing::subscriber::set_default(subscriber);
        run("purge", async { Err(Error::NotFound) }).await;
        drop(guard);
        let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        assert!(
            text.contains("ERROR") && text.contains("job \"purge\" failed"),
            "{text}"
        );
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
    async fn every_job_runs_at_startup(pool: PgPool) {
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
        sqlx::raw_sql(
            "UPDATE users SET dishes_cleanup_since = now() - interval '3 days';
             INSERT INTO dishes (user_id, kind, name, portions, portions_left, kcal, protein, carbs, fat, emptied_at)
             SELECT id, 'batch', 'Soupe', 4, 0, 100, 1, 1, 1, now() - interval '3 days' FROM users",
        )
        .execute(&pool)
        .await
        .unwrap();
        start(pool.clone()).await.unwrap();
        eventually(
            "the expired session and the emptied dish are gone",
            || async {
                let left: i64 = sqlx::query_scalar(
                    "SELECT (SELECT count(*) FROM sessions) + (SELECT count(*) FROM dishes)",
                )
                .fetch_one(&pool)
                .await
                .unwrap();
                left == 0
            },
        )
        .await;
    }
}
