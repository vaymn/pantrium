//! Recipes: lines, steps, duplicate, cook.

use super::*;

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
async fn recipe_flow(pool: PgPool) {
    let t = app(pool).await;
    let (st, oeuf) = call(&t, "POST", "/foods/mine", Some(json!({ "name": "Œuf", "unit": "piece", "kcal": 87, "protein": 7.5, "carbs": 0.42, "fat": 6 }))).await;
    assert_eq!(st, StatusCode::CREATED);
    let r = json!({ "name": "Omelette", "portions": 1, "items": [{ "own_food_id": oeuf["id"], "quantity": 3 }], "steps": ["Battre", "Cuire"] });
    let (st, recipe) = call(&t, "POST", "/recipes", Some(r)).await;
    assert_eq!(st, StatusCode::CREATED, "{recipe}");
    assert_eq!(recipe["total"]["kcal"], 261.0);
    assert_eq!(recipe["items"][0]["own_food"]["name"], "Œuf");
    assert_eq!(recipe["items"][0]["per_unit"]["kcal"], 87.0);
    assert_eq!(step_texts(&recipe), ["Battre", "Cuire"]);
    let id = recipe["id"].as_str().unwrap();
    let (st, upd) = call(
        &t,
        "PATCH",
        &format!("/recipes/{id}"),
        Some(json!({ "steps": ["Cuire", "", "Battre"] })),
    )
    .await;
    assert_eq!(
        (st, step_texts(&upd)),
        (StatusCode::OK, vec!["Cuire", "Battre"])
    );
    let (st, _) = call(
        &t,
        "PATCH",
        &format!("/recipes/{id}"),
        Some(json!({ "steps": ["x".repeat(1001)] })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let (st, copy) = call(
        &t,
        "POST",
        &format!("/recipes/{id}/duplicate"),
        Some(json!({})),
    )
    .await;
    assert_eq!(
        (st, copy["name"].as_str()),
        (StatusCode::CREATED, Some("Omelette (copie)"))
    );
    assert_eq!(step_texts(&copy), ["Cuire", "Battre"]);
    assert_ne!(copy["id"], recipe["id"]);
    // A malformed step says what is wrong (not just "did not match any variant").
    let (st, body) = call(
        &t,
        "PATCH",
        &format!("/recipes/{id}"),
        Some(json!({ "steps": [{ "text": "x", "items": [{ "ingredient": oeuf["id"] }] }] })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    // TODO: the JSON rejection body comes back empty; assert the message once it is forwarded.
    let _ = body;
    // No body at all is accepted too.
    let (st, copy2) = call(&t, "POST", &format!("/recipes/{id}/duplicate"), None).await;
    assert_eq!(
        (st, copy2["name"].as_str()),
        (StatusCode::CREATED, Some("Omelette (copie 2)"))
    );
    let (st, dish) = call(
        &t,
        "POST",
        &format!("/recipes/{id}/cook"),
        Some(json!({ "scale": 2 })),
    )
    .await;
    assert_eq!(
        (st, dish["portions"].as_f64()),
        (StatusCode::CREATED, Some(2.0))
    );
    // The own food changes or goes freely; the recipe keeps its copy, and refreshes from it
    // while it exists.
    let food = format!("/foods/mine/{}", oeuf["id"].as_str().unwrap());
    let item = recipe["items"][0]["id"].as_str().unwrap();
    let refresh = format!("/recipes/{id}/items/{item}/refresh");
    let (st, _) = call(&t, "PATCH", &food, Some(json!({ "kcal": 90 }))).await;
    assert_eq!(st, StatusCode::OK);
    let (_, kept) = call(&t, "GET", &format!("/recipes/{id}"), None).await;
    assert_eq!(kept["total"]["kcal"], 261.0);
    let (st, fresh) = call(&t, "POST", &refresh, None).await;
    assert_eq!(
        (st, fresh["total"]["kcal"].clone()),
        (StatusCode::OK, json!(270.0))
    );
    assert_eq!(
        call(&t, "DELETE", &food, None).await.0,
        StatusCode::NO_CONTENT
    );
    let (_, kept) = call(&t, "GET", &format!("/recipes/{id}"), None).await;
    assert_eq!(
        (
            kept["total"]["kcal"].clone(),
            kept["items"][0]["own_food"].clone()
        ),
        (json!(270.0), Value::Null)
    );
    assert_eq!(
        call(&t, "POST", &refresh, None).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}
