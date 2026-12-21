//! Food search: reference and own foods.

use super::*;

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn foods_search(pool: PgPool) {
    pantrium_core::foods::ciqual::load(
        &pool,
        "# source: Test\n1\tŒuf, cru\toeufs\t140\t12,5\t0,5\t10\n",
    )
    .await
    .unwrap();
    let t = app(pool).await;
    let (st, r) = call(&t, "GET", "/foods?q=oeuf", None).await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert_eq!(r["source"], "Test");
    assert_eq!(r["foods"][0]["name"], "Œuf, cru");
    assert_eq!(r["foods"][0]["group"], "oeufs");
    assert_eq!(r["foods"][0]["protein"], 12.5);

    assert_eq!(r["own"], json!([]));
    // The user's own foods come with the reference ones.
    call(&t, "POST", "/foods/mine", Some(json!({ "name": "Œufs de caille", "unit": "piece", "kcal": 14, "protein": 1.2, "carbs": 0, "fat": 1 }))).await;
    let (_, r) = call(&t, "GET", "/foods?q=oeuf", None).await;
    assert_eq!(r["own"][0]["name"], "Œufs de caille");
    assert_eq!(r["foods"][0]["name"], "Œuf, cru");
    let (_, mine) = call(&t, "GET", "/foods/mine", None).await;
    assert_eq!(mine.as_array().unwrap().len(), 1);

    // A line copied from a reference food, by piece.
    let body = json!({ "name": "Œufs", "portions": 1, "items": [{ "food_id": 1, "unit": "piece", "piece_grams": 50, "quantity": 2 }] });
    let (st, recipe) = call(&t, "POST", "/recipes", Some(body)).await;
    assert_eq!(st, StatusCode::CREATED, "{recipe}");
    let line = &recipe["items"][0];
    assert_eq!(
        (
            line["per_unit"]["kcal"].clone(),
            line["piece_grams"].clone()
        ),
        (json!(70.0), json!(50.0))
    );
    assert_eq!(line["food"]["name"], "Œuf, cru");
    let (st, one) = call(&t, "GET", "/foods/1", None).await;
    assert_eq!((st, one["kcal"].clone()), (StatusCode::OK, json!(140.0)));
    assert_eq!(
        call(&t, "GET", "/foods/9", None).await.0,
        StatusCode::NOT_FOUND
    );
    // The old ingredient routes are gone.
    assert_eq!(
        call(&t, "GET", "/ingredients", None).await.0,
        StatusCode::NOT_FOUND
    );
    let anon = T { auth: None, ..t };
    assert_eq!(
        call(&anon, "GET", "/foods?q=oeuf", None).await.0,
        StatusCode::UNAUTHORIZED
    );
}
