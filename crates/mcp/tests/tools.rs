use pantrium_mcp::Pantrium;
use rmcp::{
    model::{CallToolRequestParams, CallToolResult},
    service::RunningService,
    RoleClient, ServiceExt,
};
use serde_json::{json, Value};
use sqlx::PgPool;

async fn connect(pool: PgPool) -> RunningService<RoleClient, ()> {
    let user = pantrium_core::users::ensure_user(&pool, "test")
        .await
        .unwrap();
    let (server_io, client_io) = tokio::io::duplex(64 * 1024);
    tokio::spawn(async move {
        let s = Pantrium::new(pool, user).serve(server_io).await.unwrap();
        s.waiting().await.unwrap();
    });
    ().serve(client_io).await.unwrap()
}

async fn call(
    c: &RunningService<RoleClient, ()>,
    name: &'static str,
    args: Value,
) -> (bool, Value) {
    let params = CallToolRequestParams::new(name).with_arguments(args.as_object().unwrap().clone());
    let r: CallToolResult = c.call_tool(params).await.unwrap();
    let text = serde_json::to_value(&r.content[0]).unwrap()["text"]
        .as_str()
        .unwrap()
        .to_string();
    (
        r.is_error.unwrap_or(false),
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn agent_flow(pool: PgPool) {
    let c = connect(pool).await;
    let names: Vec<String> = c
        .list_all_tools()
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.name.to_string())
        .collect();
    for t in [
        "log_meal",
        "update_meal",
        "delete_meal",
        "log_activity",
        "day_summary",
        "set_goals",
        "history",
    ] {
        assert!(names.contains(&t.to_string()), "missing tool {t}");
    }

    let (err, m) = call(&c, "log_meal", json!({ "day": "2026-11-28", "slot": "dinner", "name": "Soupe", "kcal": 250, "protein": 8, "carbs": 30, "fat": 9, "note": "bol 400 ml" })).await;
    assert!(!err);
    let id = m["id"].as_str().unwrap().to_string();

    let (err, m) = call(&c, "update_meal", json!({ "id": id, "kcal": 280 })).await;
    assert!(!err);
    assert_eq!(m["kcal"], 280.0);

    call(
        &c,
        "log_activity",
        json!({ "day": "2026-11-28", "name": "Course", "minutes": 30, "kcal": 900 }),
    )
    .await;
    let (_, s) = call(&c, "day_summary", json!({ "day": "2026-11-28" })).await;
    assert_eq!(s["bonus"]["kcal"], 400.0);
    assert_eq!(s["remaining_kcal"], 2600.0 - 280.0);

    let (err, msg) = call(&c, "log_meal", json!({ "day": "2026-11-28", "slot": "dinner", "name": "", "kcal": 1, "protein": 0, "carbs": 0, "fat": 0 })).await;
    assert!(err);
    assert!(msg.as_str().unwrap().contains("name"));

    let (err, _) = call(&c, "delete_meal", json!({ "id": id })).await;
    assert!(!err);
    let (err, msg) = call(&c, "delete_meal", json!({ "id": id })).await;
    assert!(err && msg == "not found");
    c.cancel().await.unwrap();
}
