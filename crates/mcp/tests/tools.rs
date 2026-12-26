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
    assert_eq!(names.len(), 38, "tools: {names:?}");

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

    // Own foods say what their values are for, and their unit is an enum.
    let ing = tools.iter().find(|t| t.name == "create_own_food").unwrap();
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
    let c = connect(pool.clone()).await;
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
    assert!(list[0]["deletes_at"].is_null());
    // Out of stock with the automatic cleanup on: the agent can tell when it goes.
    sqlx::query("UPDATE users SET dishes_cleanup_since = now()")
        .execute(&pool)
        .await
        .unwrap();
    call(
        &c,
        "adjust_dish_stock",
        json!({ "id": d["id"], "delta": -3 }),
    )
    .await;
    let (_, list) = call(&c, "list_dishes", json!({})).await;
    assert!(list[0]["deletes_at"].is_string(), "{list}");
    let (err, _) = call(
        &c,
        "eat_dish",
        json!({ "dish_id": d["id"], "day": "2026-11-28", "portions": 10 }),
    )
    .await;
    assert!(err);
    c.cancel().await.unwrap();
}

/// sport_in_goal false: a logged activity raises the remaining kcal; true: it changes nothing.
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn activity_bonus_follows_sport_in_goal(pool: PgPool) {
    let c = connect(pool.clone()).await;
    let remaining = |s: &Value| s["remaining_kcal"].as_f64().unwrap();
    let day = |d: &str| json!({ "day": d });

    let (_, g) = call(&c, "get_goals", json!({})).await;
    assert_eq!(g["sport_in_goal"], false);
    let before = remaining(&call(&c, "day_summary", day("2026-11-28")).await.1);
    let act = json!({ "day": "2026-11-28", "name": "Vélo", "minutes": 60, "kcal": 500 });
    let (err, a) = call(&c, "log_activity", act).await;
    assert!(!err, "{a}");
    let s = call(&c, "day_summary", day("2026-11-28")).await.1;
    assert_eq!(remaining(&s), before + 250.0, "{s}");
    assert_eq!(s["bonus"]["kcal"], 250.0);

    // Set by apply_goals from the questionnaire; set directly here.
    sqlx::query("UPDATE goals SET sport_in_goal = true")
        .execute(&pool)
        .await
        .unwrap();
    let (_, g) = call(&c, "get_goals", json!({})).await;
    assert_eq!(g["sport_in_goal"], true);
    let before = remaining(&call(&c, "day_summary", day("2026-11-29")).await.1);
    let act = json!({ "day": "2026-11-29", "name": "Vélo", "minutes": 60, "kcal": 500 });
    let (err, a) = call(&c, "log_activity", act).await;
    assert!(!err, "{a}");
    let s = call(&c, "day_summary", day("2026-11-29")).await.1;
    assert_eq!(remaining(&s), before, "{s}");
    assert_eq!(s["bonus"]["kcal"], 0.0);
    c.cancel().await.unwrap();
}

/// Goals recomputed with the trends (#193): returned by get_expenditure_estimate, applied with
/// apply_goals only.
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn expenditure_estimate_returns_the_update(pool: PgPool) {
    let c = connect(pool).await;
    let answers = json!({ "sex": "male", "birth_year": 1990, "height_cm": 178, "weight_kg": 95,
        "body": "unknown", "work": "seated", "walking": "medium", "logs_sport": true, "aim": "maintain" });
    let (_, est) = call(&c, "estimate_goals", json!({ "answers": answers })).await;
    let (err, g) = call(&c, "apply_goals", json!({ "answers": answers, "kcal": est["kcal"], "protein": est["protein"], "carbs": est["carbs"], "fat": est["fat"] })).await;
    assert!(!err, "{g}");
    let (_, e) = call(&c, "get_expenditure_estimate", json!({})).await;
    assert_eq!(e["update"], Value::Null);
    let (err, w) = call(&c, "log_weight", json!({ "kg": 80 })).await;
    assert!(!err, "{w}");
    let (_, e) = call(&c, "get_expenditure_estimate", json!({})).await;
    let u = &e["update"];
    assert!(u["kcal_change"].as_f64().unwrap() <= -50.0, "{e}");
    assert_eq!(u["weight_kg"], json!({ "before": 95.0, "after": 80.0 }));
    // Nothing applied until apply_goals.
    assert_eq!(
        call(&c, "get_goals", json!({})).await.1["kcal"],
        est["kcal"]
    );
    let new = &u["estimate"];
    let (err, g) = call(&c, "apply_goals", json!({ "answers": u["answers"], "kcal": new["kcal"], "protein": new["protein"], "carbs": new["carbs"], "fat": new["fat"] })).await;
    assert!(!err, "{g}");
    assert_eq!(g["kcal"], new["kcal"]);
    assert_eq!(
        call(&c, "get_expenditure_estimate", json!({})).await.1["update"],
        Value::Null
    );
    c.cancel().await.unwrap();
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn measurement_tools(pool: PgPool) {
    let c = connect(pool).await;
    let today = pantrium_core::clock::today(chrono_tz::Europe::Paris);
    let earlier = (today - chrono::Duration::days(7)).to_string();
    let (err, m) = call(
        &c,
        "log_measurements",
        json!({ "day": earlier, "waist": 92, "body_fat_pct": 23.5 }),
    )
    .await;
    assert!(!err, "{m}");
    let (err, m) = call(&c, "log_measurements", json!({ "waist": 90.5 })).await;
    assert!(!err, "{m}");
    let (_, m) = call(
        &c,
        "log_measurements",
        json!({ "hips": 101, "body_fat_pct": 22.3, "note": "à jeun" }),
    )
    .await;
    assert_eq!(
        (m["day"].as_str(), m["waist"].clone(), m["hips"].clone()),
        (Some(today.to_string().as_str()), json!(90.5), json!(101.0))
    );
    for (bad, says) in [
        (json!({}), "au moins une mesure"),
        (json!({ "waist": 400 }), "entre 10 et 300 cm"),
        (json!({ "belly": 90 }), "belly"),
        (json!({ "body_fat_pct": 2 }), "entre 3 et 70 %"),
        (json!({ "body_fat_pct": 71 }), "entre 3 et 70 %"),
    ] {
        let (err, e) = call(&c, "log_measurements", bad.clone()).await;
        assert!(err, "{bad} → {e}");
        assert!(e.to_string().contains(says), "{bad} → {e}");
    }
    let (_, l) = call(&c, "list_measurements", json!({})).await;
    assert_eq!(l["measurements"].as_array().unwrap().len(), 2);
    assert_eq!(l["changes"]["waist"]["change"], -1.5);
    assert_eq!(l["changes"]["hips"]["change"], 0.0);
    assert_eq!(l["changes"]["body_fat_pct"]["change"], -1.2);
    let (err, _) = call(&c, "delete_measurements", json!({ "day": earlier })).await;
    assert!(!err);
    let (err, _) = call(&c, "delete_measurements", json!({ "day": earlier })).await;
    assert!(err);
    c.cancel().await.unwrap();
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn recipe_tools(pool: PgPool) {
    let c = connect(pool).await;
    let (err, riz) = call(
        &c,
        "create_own_food",
        json!({ "name": "Riz cru maison", "kcal": 350, "protein": 7, "carbs": 78, "fat": 1 }),
    )
    .await;
    assert!(!err, "{riz}");
    let (err, r) = call(&c, "create_recipe", json!({ "name": "Riz", "portions": 2, "items": [{ "own_food_id": riz["id"], "name": "Riz cru", "quantity": 200 }], "steps": ["Rincer", "Cuire"] })).await;
    assert!(!err, "{r}");
    assert_eq!(r["per_portion"]["kcal"], 350.0);
    assert_eq!(step_texts(&r), ["Rincer", "Cuire"]);
    let line = r["items"][0]["id"].clone();
    let (err, r2) = call(
        &c,
        "update_recipe",
        json!({ "id": r["id"], "changes": { "steps": [{ "text": "Cuire", "items": [{ "item": 0, "quantity": 150 }] }, "Rincer"] } }),
    )
    .await;
    assert!(!err, "{r2}");
    let (_, list) = call(&c, "list_recipes", json!({})).await;
    assert_eq!(step_texts(&list[0]), ["Cuire", "Rincer"]);
    assert_eq!(
        list[0]["steps"][0]["items"],
        json!([{ "item_id": line, "name": "Riz cru", "unit": "g", "quantity": 150.0 }])
    );
    // A line that does not exist is refused.
    let (err, _) = call(
        &c,
        "update_recipe",
        json!({ "id": r["id"], "changes": { "steps": [{ "text": "x", "items": [{ "item": 1 }] }] } }),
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
    // Keeping a line by id with a new quantity.
    let (err, r3) = call(
        &c,
        "update_recipe",
        json!({ "id": r["id"], "changes": { "items": [{ "id": line, "quantity": 400 }] } }),
    )
    .await;
    assert!(!err, "{r3}");
    assert_eq!(
        (r3["items"][0]["id"].clone(), r3["total"]["kcal"].clone()),
        (line.clone(), json!(1400.0))
    );
    let (err, copy) = call(
        &c,
        "duplicate_recipe",
        json!({ "recipe_id": r["id"], "name": "Riz variante" }),
    )
    .await;
    assert!(!err, "{copy}");
    assert_eq!(copy["name"].as_str(), Some("Riz variante"));
    assert_eq!(step_texts(&copy), ["Cuire", "Rincer"]);
    let (err, d) = call(&c, "cook_recipe", json!({ "recipe_id": r["id"] })).await;
    assert!(!err, "{d}");
    assert_eq!(d["portions_left"], 2.0);
    // Own foods go freely: the recipe keeps its copy.
    let (err, msg) = call(&c, "delete_own_food", json!({ "id": riz["id"] })).await;
    assert!(!err, "{msg}");
    let (_, list) = call(&c, "list_own_foods", json!({})).await;
    assert_eq!(list, json!([]));
    let (_, recipes) = call(&c, "list_recipes", json!({})).await;
    assert_eq!(recipes[1]["total"]["kcal"], 1400.0);
    c.cancel().await.unwrap();
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn import_recipe_tool(pool: PgPool) {
    pantrium_core::foods::ciqual::load(
        &pool,
        "# source: Test\n1\tŒuf, cru\toeufs\t140\t12,5\t0,5\t10\n2\tRiz basmati, cuit\tcéréales\t130\t3\t28\t0,3\n",
    )
    .await
    .unwrap();
    let c = connect(pool).await;
    let (err, sauce) = call(
        &c,
        "create_own_food",
        json!({ "name": "Sauce soja Marque", "kcal": 60, "protein": 8, "carbs": 5, "fat": 0 }),
    )
    .await;
    assert!(!err, "{sauce}");
    // The search gives both kinds.
    let (err, found) = call(&c, "search_foods", json!({ "query": "soja" })).await;
    assert!(!err, "{found}");
    assert_eq!(
        (found["own"][0]["id"].clone(), found["foods"].clone()),
        (sauce["id"].clone(), json!([]))
    );
    let (_, found) = call(&c, "search_foods", json!({ "query": "oeuf" })).await;
    assert_eq!(found["foods"][0]["id"], 1);

    // Import: one from the table by piece, one from an own food, one estimated.
    let recipe = |dry_run: bool| {
        json!({
            "name": "Riz aux œufs",
            "portions": 2,
            "ingredients": [
                { "name": "Œufs", "unit": "piece", "quantity": 2, "food_id": 1, "piece_grams": 50 },
                { "name": "Riz basmati cuit", "quantity": 300, "food_id": 2 },
                { "name": "Sauce soja", "quantity": 10, "own_food_id": sauce["id"] },
                { "name": "Gomasio", "quantity": 5, "kcal": 600, "protein": 20, "carbs": 10, "fat": 50 }
            ],
            "steps": ["Cuire le riz", { "text": "Ajouter les œufs battus", "ingredients": [{ "name": "oeufs" }] }],
            "dry_run": dry_run
        })
    };
    let (err, dry) = call(&c, "import_recipe", recipe(true)).await;
    assert!(!err, "{dry}");
    assert_eq!(
        (dry["dry_run"].as_bool(), dry["estimated"].clone()),
        (Some(true), json!(["Gomasio"]))
    );
    let (_, list) = call(&c, "list_recipes", json!({})).await;
    assert_eq!(list, json!([]));
    let (err, r) = call(&c, "import_recipe", recipe(false)).await;
    assert!(!err, "{r}");
    assert_eq!(r["recipe"]["total"]["kcal"], 140.0 + 390.0 + 6.0 + 30.0);
    assert_eq!(r["recipe"]["items"][1]["food"]["id"], 2);
    assert_eq!(r["recipe"]["items"][2]["own_food"]["id"], sauce["id"]);
    assert_eq!(r["recipe"]["steps"][1]["items"][0]["name"], "Œufs");
    let (_, own) = call(&c, "list_own_foods", json!({})).await;
    assert_eq!(
        own.as_array().unwrap().len(),
        1,
        "an import creates no own food"
    );

    // Errors name the ingredient.
    for (ing, why) in [
        (json!({ "name": "Safran", "quantity": 1 }), "Safran"),
        (
            json!({ "name": "Riz cru", "quantity": 1, "food_id": 2, "kcal": 1 }),
            "not both",
        ),
        (
            json!({ "name": "Pomme", "unit": "piece", "quantity": 1, "piece_grams": 150, "kcal": 80, "protein": 0, "carbs": 20, "fat": 0 }),
            "only used with food_id",
        ),
    ] {
        let (err, msg) = call(
            &c,
            "import_recipe",
            json!({ "name": "X", "portions": 1, "ingredients": [ing] }),
        )
        .await;
        assert!(
            err && msg.to_string().contains(why),
            "{msg} should say {why}"
        );
    }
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
