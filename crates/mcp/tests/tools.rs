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
        let s = Pantrium::new(pool, Some(user), chrono_tz::Europe::Paris)
            .serve(server_io)
            .await
            .unwrap();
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

/// Texts of a recipe's steps.
fn step_texts(r: &Value) -> Vec<&str> {
    r["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["text"].as_str().unwrap())
        .collect()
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
    // One per #[tool] across the tool routers: a router left out of Pantrium::tool_router()
    // would drop a whole group.
    assert_eq!(names.len(), 36, "tools: {names:?}");

    let (err, m) = call(&c, "log_meal", json!({ "day": "2026-11-28", "slot": "dinner", "name": "Soupe", "kcal": 250, "protein": 8, "carbs": 30, "fat": 9, "note": "bol 400 ml" })).await;
    assert!(!err);
    let id = m["id"].as_str().unwrap().to_string();

    let (err, m) = call(
        &c,
        "update_meal",
        json!({ "id": id, "changes": { "kcal": 280 } }),
    )
    .await;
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

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn update_schema_and_unknown_fields(pool: PgPool) {
    let c = connect(pool).await;
    let tools = c.list_all_tools().await.unwrap();
    let upd = tools.iter().find(|t| t.name == "update_meal").unwrap();
    let schema = serde_json::to_value(&upd.input_schema).unwrap();
    let required: Vec<&str> = schema["required"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert!(
        required.contains(&"id") && required.contains(&"changes"),
        "{schema}"
    );
    let patch = &schema["$defs"]["MealPatch"]["properties"];
    assert_eq!(
        patch["kcal"]["type"], "number",
        "kcal must not be nullable: {patch}"
    );
    assert!(patch["kcal"]["description"]
        .as_str()
        .unwrap()
        .contains("kcal"));
    assert!(patch["protein"]["description"]
        .as_str()
        .unwrap()
        .contains("grams"));
    assert_eq!(patch["note"]["type"], json!(["string", "null"]));

    // Ingredients say what their macros are for, and their unit is an enum.
    let ing = tools
        .iter()
        .find(|t| t.name == "create_ingredient")
        .unwrap();
    let schema = serde_json::to_value(&ing.input_schema).unwrap();
    assert!(schema["properties"]["kcal"]["description"]
        .as_str()
        .unwrap()
        .contains("per piece"));
    let units: Vec<&str> = schema["$defs"]["Unit"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["const"].as_str().unwrap())
        .collect();
    assert_eq!(units, ["g", "piece"]);
    assert_eq!(schema["properties"]["unit"]["default"], "g");

    let log = tools.iter().find(|t| t.name == "log_activity").unwrap();
    let props = serde_json::to_value(&log.input_schema).unwrap()["properties"].clone();
    assert!(props["minutes"]["description"]
        .as_str()
        .unwrap()
        .contains("minutes"));

    let (_, m) = call(&c, "log_meal", json!({ "day": "2026-11-28", "slot": "lunch", "name": "Soupe", "kcal": 250, "protein": 8, "carbs": 30, "fat": 9 })).await;
    let id = m["id"].as_str().unwrap();
    // A typo must not silently succeed.
    let params = CallToolRequestParams::new("update_meal").with_arguments(
        json!({ "id": id, "changes": { "kcals": 999 } })
            .as_object()
            .unwrap()
            .clone(),
    );
    let failed = match c.call_tool(params).await {
        Err(_) => true,
        Ok(r) => r.is_error.unwrap_or(false),
    };
    assert!(failed, "unknown field was accepted");

    let (_, a) = call(
        &c,
        "log_activity",
        json!({ "day": "2026-11-28", "name": "Vélo", "minutes": 45, "kcal": 300 }),
    )
    .await;
    let (err, a) = call(
        &c,
        "update_activity",
        json!({ "id": a["id"], "changes": { "minutes": null } }),
    )
    .await;
    assert!(!err);
    assert!(a["minutes"].is_null());
    c.cancel().await.unwrap();
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn dish_tools(pool: PgPool) {
    let c = connect(pool).await;
    let (err, d) = call(
        &c,
        "create_dish",
        json!({ "kind": "batch", "name": "Soupe", "portions": 4, "macros_for": "total",
        "default_slot": "dinner", "kcal": 1200, "protein": 40, "carbs": 160, "fat": 48 }),
    )
    .await;
    assert!(!err, "{d}");
    let (err, e) = call(
        &c,
        "eat_dish",
        json!({ "dish_id": d["id"], "day": "2026-11-28" }),
    )
    .await;
    assert!(!err, "{e}");
    assert_eq!(e["dish"]["portions_left"], 3.0);
    assert_eq!(e["meal"]["kcal"], 300.0);
    let (_, list) = call(&c, "list_dishes", json!({})).await;
    assert_eq!(list[0]["name"], "Soupe");
    let (err, _) = call(
        &c,
        "eat_dish",
        json!({ "dish_id": d["id"], "day": "2026-11-28", "portions": 10 }),
    )
    .await;
    assert!(err);
    c.cancel().await.unwrap();
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn recipe_tools(pool: PgPool) {
    let c = connect(pool).await;
    let (err, riz) = call(
        &c,
        "create_ingredient",
        json!({ "name": "Riz cru", "kcal": 350, "protein": 7, "carbs": 78, "fat": 1 }),
    )
    .await;
    assert!(!err, "{riz}");
    let (err, r) = call(&c, "create_recipe", json!({ "name": "Riz", "portions": 2, "items": [{ "ingredient_id": riz["id"], "quantity": 200 }], "steps": ["Rincer", "Cuire"] })).await;
    assert!(!err, "{r}");
    assert_eq!(r["per_portion"]["kcal"], 350.0);
    assert_eq!(step_texts(&r), ["Rincer", "Cuire"]);
    let (err, r2) = call(
        &c,
        "update_recipe",
        json!({ "id": r["id"], "changes": { "steps": [{ "text": "Cuire", "items": [{ "ingredient_id": riz["id"], "quantity": 150 }] }, "Rincer"] } }),
    )
    .await;
    assert!(!err, "{r2}");
    let (_, list) = call(&c, "list_recipes", json!({})).await;
    assert_eq!(step_texts(&list[0]), ["Cuire", "Rincer"]);
    assert_eq!(
        list[0]["steps"][0]["items"],
        json!([{ "ingredient_id": riz["id"], "ingredient": "Riz cru", "unit": "g", "quantity": 150.0 }])
    );
    // An ingredient outside the recipe is refused.
    let (err, _) = call(
        &c,
        "update_recipe",
        json!({ "id": r["id"], "changes": { "steps": [{ "text": "x", "items": [{ "ingredient_id": r["id"] }] }] } }),
    )
    .await;
    assert!(err);
    let (err, _) = call(
        &c,
        "update_recipe",
        json!({ "id": r["id"], "changes": { "steps": null } }),
    )
    .await;
    assert!(err, "null steps must be rejected");
    let (err, copy) = call(
        &c,
        "duplicate_recipe",
        json!({ "recipe_id": r["id"], "name": "Riz variante" }),
    )
    .await;
    assert!(!err, "{copy}");
    assert_eq!(
        (copy["name"].as_str(), &copy["steps"]),
        (Some("Riz variante"), &list[0]["steps"])
    );
    let (err, d) = call(&c, "cook_recipe", json!({ "recipe_id": r["id"] })).await;
    assert!(!err, "{d}");
    assert_eq!(d["portions_left"], 2.0);
    let (err, msg) = call(&c, "delete_ingredient", json!({ "id": riz["id"] })).await;
    assert!(err, "{msg}");
    c.cancel().await.unwrap();
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn import_recipe_tool(pool: PgPool) {
    let c = connect(pool).await;
    let (err, riz) = call(
        &c,
        "create_ingredient",
        json!({ "name": "Riz basmati cru", "kcal": 350, "protein": 7, "carbs": 78, "fat": 1 }),
    )
    .await;
    assert!(!err, "{riz}");
    let recipe = |dry_run: bool| {
        json!({
            "name": "Riz aux œufs",
            "portions": 2,
            "ingredients": [
                { "name": "riz basmati CRU", "quantity": 150 },
                { "name": "Œuf", "unit": "piece", "quantity": 2, "kcal": 87, "protein": 7.5, "carbs": 0.4, "fat": 6 }
            ],
            "steps": ["Cuire le riz", { "text": "Ajouter les œufs battus", "ingredients": [{ "name": "oeuf" }] }],
            "dry_run": dry_run
        })
    };
    let (err, dry) = call(&c, "import_recipe", recipe(true)).await;
    assert!(!err, "{dry}");
    assert_eq!(
        (
            dry["dry_run"].as_bool(),
            dry["created"].as_array().unwrap().len()
        ),
        (Some(true), 1)
    );
    let (_, list) = call(&c, "list_recipes", json!({})).await;
    assert_eq!(list, json!([]));

    let (err, r) = call(&c, "import_recipe", recipe(false)).await;
    assert!(!err, "{r}");
    assert_eq!(r["reused"][0]["ingredient"]["id"], riz["id"]);
    assert_eq!(r["created"][0]["name"], "Œuf");
    assert_eq!(r["recipe"]["steps"][1]["items"][0]["ingredient"], "Œuf");
    let (_, list) = call(&c, "list_recipes", json!({})).await;
    assert_eq!(list.as_array().unwrap().len(), 1);

    // A new ingredient without macros fails, and tells which one.
    let (err, msg) = call(
        &c,
        "import_recipe",
        json!({ "name": "X", "portions": 1, "ingredients": [{ "name": "Safran", "quantity": 1 }] }),
    )
    .await;
    assert!(err);
    assert!(msg.to_string().contains("Safran"), "{msg}");
    c.cancel().await.unwrap();
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn reference_foods_tools(pool: PgPool) {
    pantrium_core::foods::load(
        &pool,
        "# source: Test\n1\tŒuf, cru\toeufs\t140\t12,5\t0,5\t10\n2\tRiz basmati, cuit\tcéréales\t130\t3\t28\t0,3\n",
    )
    .await
    .unwrap();
    let c = connect(pool).await;
    let (err, found) = call(&c, "search_foods", json!({ "query": "oeuf" })).await;
    assert!(!err, "{found}");
    assert_eq!(found[0]["id"], 1);

    let (err, oeuf) = call(
        &c,
        "create_ingredient_from_food",
        json!({ "food_id": 1, "name": "Œuf", "unit": "piece", "piece_grams": 50 }),
    )
    .await;
    assert!(!err, "{oeuf}");
    assert_eq!(oeuf["kcal"], 70.0);

    // Import: one reused, one from the table, one estimated.
    let recipe = |dry_run: bool| {
        json!({
            "name": "Riz aux œufs",
            "portions": 2,
            "ingredients": [
                { "name": "oeuf", "unit": "piece", "quantity": 2 },
                { "name": "Riz basmati cuit", "quantity": 300, "food_id": 2 },
                { "name": "Sauce soja Marque", "quantity": 10, "kcal": 60, "protein": 8, "carbs": 5, "fat": 0 }
            ],
            "dry_run": dry_run
        })
    };
    let (err, dry) = call(&c, "import_recipe", recipe(true)).await;
    assert!(!err, "{dry}");
    let (_, ings) = call(&c, "list_ingredients", json!({})).await;
    assert_eq!(ings.as_array().unwrap().len(), 1, "dry run saved nothing");
    let (err, r) = call(&c, "import_recipe", recipe(false)).await;
    assert!(!err, "{r}");
    assert_eq!(r["reused"][0]["ingredient"]["id"], oeuf["id"]);
    assert_eq!(r["created"][0]["food"]["id"], 2);
    assert_eq!(r["created"][0]["kcal"], 130.0);
    assert_eq!(r["created"][1]["food"], Value::Null);
    assert_eq!(r["recipe"]["total"]["kcal"], 140.0 + 390.0 + 6.0);

    let (err, msg) = call(
        &c,
        "import_recipe",
        json!({ "name": "X", "portions": 1, "ingredients": [{ "name": "Riz cru", "quantity": 1, "food_id": 2, "kcal": 1 }] }),
    )
    .await;
    assert!(err && msg.to_string().contains("not both"), "{msg}");
    let (err, msg) = call(
        &c,
        "import_recipe",
        json!({ "name": "X", "portions": 1, "ingredients": [{ "name": "Pomme", "unit": "piece", "quantity": 1, "piece_grams": 150, "kcal": 80, "protein": 0, "carbs": 20, "fat": 0 }] }),
    )
    .await;
    assert!(
        err && msg.to_string().contains("only used with food_id"),
        "{msg}"
    );
    c.cancel().await.unwrap();
}

/// The tool list as agents see it (names, descriptions, parameter schemas), compared with
/// `tests/tool_schemas.json`: refactors must not change it by accident. After an intended change,
/// regenerate with `UPDATE_SCHEMAS=1 cargo test -p pantrium-mcp tool_schemas` and review the diff.
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn tool_schemas_snapshot(pool: PgPool) {
    let c = connect(pool).await;
    let mut tools: Vec<Value> = c
        .list_all_tools()
        .await
        .unwrap()
        .into_iter()
        .map(|t| {
            json!({
                "name": t.name,
                "description": t.description,
                "input_schema": Value::Object((*t.input_schema).clone()),
            })
        })
        .collect();
    tools.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let got = serde_json::to_string_pretty(&tools).unwrap() + "\n";
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/tool_schemas.json");
    if std::env::var_os("UPDATE_SCHEMAS").is_some() {
        std::fs::write(path, &got).unwrap();
    }
    let want = std::fs::read_to_string(path).expect("run with UPDATE_SCHEMAS=1 once");
    assert!(
        got == want,
        "tool schemas changed: run with UPDATE_SCHEMAS=1 and review the diff"
    );
}
