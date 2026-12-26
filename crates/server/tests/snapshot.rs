//! The API's responses as the SPA reads them, compared with `tests/api_snapshot.json`: refactors
//! must not change a field, a value or a status by accident. One scripted dataset goes through the
//! whole router; ids become `<id1>`, `<id2>`… (by first appearance, so links between objects
//! still show), timestamps `<ts>`, and days are written relative to today (`D`, `D-3`) since the
//! weigh-in rules depend on today. After an intended change, regenerate with
//! `UPDATE_SNAPSHOT=1 cargo test -p pantrium-server --test snapshot` and review the diff.

use std::collections::HashMap;

use axum::{
    body::Body,
    http::{Request, StatusCode},
    Router,
};
use chrono::{Datelike, NaiveDate};
use http_body_util::BodyExt;
use pantrium_server::{app as build_app, AppState};
use serde_json::{json, Map, Value};
use sqlx::PgPool;
use tower::ServiceExt;

struct Client {
    router: Router,
    /// `Authorization` header; `None` sends the request anonymously.
    auth: Option<String>,
}

async fn client(pool: &PgPool, email: &str) -> Client {
    let id = pantrium_core::auth::set_password(pool, email, "mot de passe test")
        .await
        .unwrap();
    let (_, secret) = pantrium_core::auth::create_token(pool, id, "tests")
        .await
        .unwrap();
    let state = AppState {
        pool: pool.clone(),
        tz: chrono_tz::Europe::Paris,
        secure_cookie: true,
        trust_proxy: false,
        allowed_hosts: vec!["localhost".into()],
        login_limiter: Default::default(),
        signup: true,
        signup_limiter: Default::default(),
    };
    Client {
        router: build_app(state, None),
        auth: Some(format!("Bearer {secret}")),
    }
}

/// The recorded responses, in order, and how ids are renamed.
struct Recorder {
    today: NaiveDate,
    ids: HashMap<String, String>,
    out: Vec<Value>,
}

impl Recorder {
    /// Sends the request, records `name: {status, body}` (and `set_cookie`, its value masked, when
    /// the response sets one) and returns the raw body.
    async fn call(
        &mut self,
        c: &Client,
        name: &str,
        method: &str,
        uri: &str,
        body: Option<Value>,
    ) -> Value {
        let mut req = Request::builder()
            .method(method)
            .uri(format!("/api{uri}"))
            .header("host", "localhost");
        if let Some(a) = &c.auth {
            req = req.header("authorization", a);
        }
        let body = match body {
            Some(b) => {
                req = req.header("content-type", "application/json");
                Body::from(b.to_string())
            }
            None => Body::empty(),
        };
        let res = c
            .router
            .clone()
            .oneshot(req.body(body).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let cookie = res
            .headers()
            .get(axum::http::header::SET_COOKIE)
            .map(|v| mask_cookie(v.to_str().unwrap()));
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let v: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        assert!(
            status.is_success()
                || status == StatusCode::UNPROCESSABLE_ENTITY
                || status == StatusCode::UNAUTHORIZED,
            "{name}: {status} {v}"
        );
        let masked = self.mask(&v, None);
        let mut entry = json!({ "name": name, "status": status.as_u16(), "body": masked });
        if let Some(c) = cookie {
            entry["set_cookie"] = Value::String(c);
        }
        self.out.push(entry);
        v
    }

    fn mask(&mut self, v: &Value, key: Option<&str>) -> Value {
        match v {
            Value::String(s) => Value::String(self.mask_str(s)),
            // The questionnaire's birth year follows today (a fixed age).
            Value::Number(n) if key == Some("birth_year") => Value::String(format!(
                "Y{}",
                n.as_i64().unwrap() - self.today.year() as i64
            )),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.mask(x, None)).collect()),
            Value::Object(o) => {
                let mut m = Map::new();
                for (k, x) in o {
                    m.insert(k.clone(), self.mask(x, Some(k)));
                }
                Value::Object(m)
            }
            other => other.clone(),
        }
    }

    fn mask_str(&mut self, s: &str) -> String {
        if s.starts_with("pnt_") {
            return "<secret>".into();
        }
        if s.len() == 36 && uuid::Uuid::parse_str(s).is_ok() {
            let n = self.ids.len() + 1;
            return self
                .ids
                .entry(s.to_string())
                .or_insert_with(|| format!("<id{n}>"))
                .clone();
        }
        if chrono::DateTime::parse_from_rfc3339(s).is_ok() {
            return "<ts>".into();
        }
        if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
            let n = (d - self.today).num_days();
            return match n {
                0 => "D".into(),
                n if n > 0 => format!("D+{n}"),
                n => format!("D{n}"),
            };
        }
        s.to_string()
    }
}

/// A `Set-Cookie` header with its value masked (attributes kept).
fn mask_cookie(c: &str) -> String {
    match c.split_once('=') {
        Some((name, rest)) => {
            let (value, attrs) = rest.split_once(';').unwrap_or((rest, ""));
            let value = if value.is_empty() { "" } else { "<token>" };
            format!("{name}={value};{attrs}")
        }
        None => c.to_string(),
    }
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn api_snapshot(pool: PgPool) {
    pantrium_core::foods::ciqual::load(
        &pool,
        "# source: Test\n1\tŒuf, cru\toeufs\t140\t12,5\t0,5\t10\n2\tPomme, crue\tfruits\t53\t0,3\t11,6\t0,2\n",
    )
    .await
    .unwrap();
    let today = pantrium_core::clock::today(chrono_tz::Europe::Paris);
    let day = |n: i64| (today - chrono::Duration::days(n)).to_string();
    let mut r = Recorder {
        today,
        ids: HashMap::new(),
        out: Vec::new(),
    };

    // A: questionnaire, three weeks of weigh-ins, meals and sessions → observed expenditure.
    let a = client(&pool, "a@exemple.fr").await;
    r.call(&a, "me", "GET", "/auth/me", None).await;
    r.call(&a, "profile (empty)", "GET", "/profile", None).await;
    r.call(
        &a,
        "expenditure (empty)",
        "GET",
        "/weights/expenditure",
        None,
    )
    .await;
    let answers = json!({ "sex": "male", "birth_year": today.year() - 35, "height_cm": 178, "weight_kg": 80,
        "body": "unknown", "work": "seated", "walking": "medium", "logs_sport": true, "aim": "maintain" });
    let est = r
        .call(
            &a,
            "estimate",
            "POST",
            "/profile/estimate",
            Some(answers.clone()),
        )
        .await;
    let apply = json!({ "answers": answers, "kcal": est["kcal"], "protein": est["protein"], "carbs": est["carbs"], "fat": est["fat"] });
    r.call(&a, "apply", "POST", "/profile/apply", Some(apply))
        .await;
    for n in (0..21).rev() {
        let kg = 80.0 - (20 - n) as f64 * 0.5 / 7.0;
        let w = json!({ "day": day(n), "kg": kg });
        let meal = json!({ "day": day(n), "slot": "lunch", "name": "Repas", "kcal": 3000, "protein": 150, "carbs": 350, "fat": 100 });
        if n == 0 {
            r.call(&a, "log weight", "POST", "/weights", Some(w)).await;
            r.call(&a, "log meal", "POST", "/meals", Some(meal)).await;
        } else {
            r.call(&a, "-", "POST", "/weights", Some(w)).await;
            r.call(&a, "-", "POST", "/meals", Some(meal)).await;
        }
        if n % 2 == 0 {
            let act = json!({ "day": day(n), "name": "Vélo", "minutes": 40, "kcal": 300, "note": "estimé" });
            r.call(&a, "-", "POST", "/activities", Some(act)).await;
        }
    }
    r.out.retain(|e| e["name"] != "-");
    r.call(&a, "profile", "GET", "/profile", None).await;
    r.call(&a, "goals", "GET", "/goals", None).await;
    r.call(
        &a,
        "expenditure (proposal)",
        "GET",
        "/weights/expenditure",
        None,
    )
    .await;
    let uri = format!("/weights?from={}&to={}", day(9), day(0));
    r.call(&a, "weights", "GET", &uri, None).await;
    let uri = format!("/days?from={}&to={}", day(6), day(0));
    r.call(&a, "range", "GET", &uri, None).await;
    let uri = format!("/meals?day={}", day(0));
    r.call(&a, "meals", "GET", &uri, None).await;
    let uri = format!("/activities?day={}", day(0));
    r.call(&a, "activities", "GET", &uri, None).await;

    // Dishes and the day view.
    let dish = json!({ "kind": "batch", "name": "Chili", "portions": 6, "macros_for": "total", "default_slot": "dinner",
                       "kcal": 3600, "protein": 240, "carbs": 360, "fat": 120 });
    let d = r
        .call(&a, "create dish", "POST", "/dishes", Some(dish))
        .await;
    let id = d["id"].as_str().unwrap().to_string();
    let eat = json!({ "day": day(0), "portions": 1.5 });
    r.call(
        &a,
        "eat dish",
        "POST",
        &format!("/dishes/{id}/eat"),
        Some(eat),
    )
    .await;
    r.call(
        &a,
        "stock",
        "POST",
        &format!("/dishes/{id}/stock"),
        Some(json!({ "delta": -0.5 })),
    )
    .await;
    let rec = json!({ "kind": "recurring", "name": "Yaourt", "default_slot": "snack", "kcal": 120, "protein": 10, "carbs": 15, "fat": 3 });
    r.call(&a, "create recurring", "POST", "/dishes", Some(rec))
        .await;
    r.call(&a, "dishes", "GET", "/dishes", None).await;
    r.call(&a, "dishes cleanup", "GET", "/dishes/cleanup", None)
        .await;
    r.call(&a, "day", "GET", &format!("/days/{}", day(0)), None)
        .await;
    r.call(&a, "422", "POST", "/meals", Some(json!({ "day": day(0), "slot": "lunch", "name": " ", "kcal": 1, "protein": 0, "carbs": 0, "fat": 0 })))
        .await;

    // Foods and recipes.
    let own = json!({ "name": "Œufs de caille", "unit": "piece", "kcal": 14, "protein": 1.2, "carbs": 0, "fat": 1 });
    let own = r
        .call(&a, "create own food", "POST", "/foods/mine", Some(own))
        .await;
    r.call(&a, "own foods", "GET", "/foods/mine", None).await;
    r.call(&a, "food search", "GET", "/foods?q=oeuf", None)
        .await;
    r.call(&a, "food", "GET", "/foods/2", None).await;
    let recipe = json!({ "name": "Omelette aux pommes", "portions": 2, "default_slot": "breakfast",
        "description": "Rapide",
        "items": [
            { "food_id": 1, "unit": "piece", "piece_grams": 50, "quantity": 4 },
            { "food_id": 2, "quantity": 150 },
            { "own_food_id": own["id"], "quantity": 6 },
            { "name": "Beurre", "kcal": 740, "protein": 0.7, "carbs": 0.6, "fat": 82, "quantity": 10 }
        ],
        "steps": [
            { "text": "Battre les œufs", "items": [{ "item": 0 }, { "item": 2 }] },
            { "text": "Cuire au beurre avec les pommes", "items": [{ "item": 1, "quantity": 100 }, { "item": 3 }] }
        ] });
    let recipe = r
        .call(&a, "create recipe", "POST", "/recipes", Some(recipe))
        .await;
    let rid = recipe["id"].as_str().unwrap().to_string();
    r.call(&a, "recipe", "GET", &format!("/recipes/{rid}"), None)
        .await;
    r.call(&a, "recipes", "GET", "/recipes", None).await;
    r.call(
        &a,
        "cook",
        "POST",
        &format!("/recipes/{rid}/cook"),
        Some(json!({ "scale": 2 })),
    )
    .await;
    r.call(
        &a,
        "duplicate",
        "POST",
        &format!("/recipes/{rid}/duplicate"),
        Some(json!({})),
    )
    .await;

    // Measurements.
    for (n, body) in [
        (
            10,
            json!({ "day": day(10), "waist": 90.5, "body_fat_pct": 22 }),
        ),
        (
            0,
            json!({ "day": day(0), "waist": 89, "hips": 100, "note": "le matin" }),
        ),
    ] {
        r.call(
            &a,
            &format!("log measurements D-{n}"),
            "POST",
            "/measurements",
            Some(body),
        )
        .await;
    }
    let uri = format!("/measurements?from={}&to={}", day(30), day(0));
    r.call(&a, "measurements", "GET", &uri, None).await;

    // B: weighs much less than answered, two body fat readings → update, then applied
    // automatically and told by the day view.
    let b = client(&pool, "b@exemple.fr").await;
    let answers = json!({ "sex": "male", "birth_year": today.year() - 35, "height_cm": 178, "weight_kg": 95,
        "body": "unknown", "work": "seated", "walking": "medium", "logs_sport": true, "aim": "maintain" });
    let est = r
        .call(
            &b,
            "B estimate",
            "POST",
            "/profile/estimate",
            Some(answers.clone()),
        )
        .await;
    let apply = json!({ "answers": answers, "kcal": est["kcal"], "protein": est["protein"], "carbs": est["carbs"], "fat": est["fat"] });
    r.call(&b, "B apply", "POST", "/profile/apply", Some(apply))
        .await;
    for n in [3, 0] {
        r.call(
            &b,
            "B weight",
            "POST",
            "/weights",
            Some(json!({ "day": day(n), "kg": 80 })),
        )
        .await;
        r.call(
            &b,
            "B body fat",
            "POST",
            "/measurements",
            Some(json!({ "day": day(n), "body_fat_pct": 24 + n / 3 * 2 })),
        )
        .await;
    }
    r.call(
        &b,
        "B expenditure (update)",
        "GET",
        "/weights/expenditure",
        None,
    )
    .await;
    r.call(
        &b,
        "B auto on",
        "PATCH",
        "/goals",
        Some(json!({ "auto_adjust": true })),
    )
    .await;
    let s = r
        .call(
            &b,
            "B day (adjusted)",
            "GET",
            &format!("/days/{}", day(0)),
            None,
        )
        .await;
    r.call(&b, "B adjustments", "GET", "/goals/adjustments", None)
        .await;
    let id = s["goals_adjusted"]["id"].as_str().unwrap().to_string();
    r.call(
        &b,
        "B undo",
        "POST",
        &format!("/goals/adjustments/{id}/undo"),
        None,
    )
    .await;
    r.call(
        &b,
        "B undo again",
        "POST",
        &format!("/goals/adjustments/{id}/undo"),
        None,
    )
    .await;
    r.call(
        &b,
        "B seen",
        "POST",
        &format!("/goals/adjustments/{id}/seen"),
        None,
    )
    .await;
    r.call(&b, "B profile", "GET", "/profile", None).await;

    // Every other write path the SPA uses.
    r.call(
        &a,
        "patch goals",
        "PATCH",
        "/goals",
        Some(json!({ "kcal": 2400, "weight_kg": 77 })),
    )
    .await;
    let answers = r.call(&a, "-", "GET", "/profile", None).await["answers"].clone();
    r.out.retain(|e| e["name"] != "-");
    r.call(
        &a,
        "save answers",
        "PUT",
        "/profile/answers",
        Some(json!({ "answers": answers })),
    )
    .await;
    r.call(&a, "dismiss", "POST", "/profile/dismiss", None)
        .await;
    r.call(
        &a,
        "delete weight",
        "DELETE",
        &format!("/weights/{}", day(0)),
        None,
    )
    .await;
    r.call(&a, "goals after delete", "GET", "/goals", None)
        .await;
    let meals = r
        .call(
            &a,
            "meals with dish",
            "GET",
            &format!("/meals?day={}", day(0)),
            None,
        )
        .await;
    let ids: Vec<(String, bool)> = meals
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["id"].as_str().unwrap().to_string(),
                m["dish_id"].is_string(),
            )
        })
        .collect();
    let (plain, _) = ids.iter().find(|(_, dish)| !dish).unwrap();
    let (from_dish, _) = ids.iter().find(|(_, dish)| *dish).unwrap();
    r.call(
        &a,
        "patch meal",
        "PATCH",
        &format!("/meals/{plain}"),
        Some(json!({ "kcal": 2900, "note": "" })),
    )
    .await;
    r.call(
        &a,
        "delete dish meal",
        "DELETE",
        &format!("/meals/{from_dish}"),
        None,
    )
    .await;
    r.call(
        &a,
        "dish stock back",
        "GET",
        &format!("/dishes/{id_dish}", id_dish = d["id"].as_str().unwrap()),
        None,
    )
    .await;
    let acts = r
        .call(&a, "-", "GET", &format!("/activities?day={}", day(0)), None)
        .await;
    r.out.retain(|e| e["name"] != "-");
    let act = acts[0]["id"].as_str().unwrap().to_string();
    r.call(
        &a,
        "patch activity",
        "PATCH",
        &format!("/activities/{act}"),
        Some(json!({ "minutes": null, "kcal": 250 })),
    )
    .await;
    r.call(
        &a,
        "delete activity",
        "DELETE",
        &format!("/activities/{act}"),
        None,
    )
    .await;
    let dish_id = d["id"].as_str().unwrap();
    r.call(
        &a,
        "patch dish",
        "PATCH",
        &format!("/dishes/{dish_id}"),
        Some(json!({ "name": "Chili sin carne", "default_slot": null })),
    )
    .await;
    r.call(
        &a,
        "patch recipe",
        "PATCH",
        &format!("/recipes/{rid}"),
        Some(json!({ "portions": 3, "steps": ["Tout mélanger"] })),
    )
    .await;
    let own_id = own["id"].as_str().unwrap();
    r.call(
        &a,
        "patch own food",
        "PATCH",
        &format!("/foods/mine/{own_id}"),
        Some(json!({ "kcal": 15 })),
    )
    .await;
    let item = recipe["items"][2]["id"].as_str().unwrap();
    r.call(
        &a,
        "refresh item",
        "POST",
        &format!("/recipes/{rid}/items/{item}/refresh"),
        None,
    )
    .await;
    r.call(
        &a,
        "delete measurements",
        "DELETE",
        &format!("/measurements/{}", day(10)),
        None,
    )
    .await;

    // Account routes (moved to routes/auth.rs).
    let anon = Client {
        router: a.router.clone(),
        auth: None,
    };
    r.call(&anon, "config", "GET", "/auth/config", None).await;
    r.call(
        &anon,
        "login refused",
        "POST",
        "/auth/login",
        Some(json!({ "email": "a@exemple.fr", "password": "faux" })),
    )
    .await;
    r.call(
        &anon,
        "login",
        "POST",
        "/auth/login",
        Some(json!({ "email": "a@exemple.fr", "password": "mot de passe test" })),
    )
    .await;
    r.call(&anon, "logout", "POST", "/auth/logout", None).await;
    r.call(&anon, "signup", "POST", "/auth/signup", Some(json!({ "email": "c@exemple.fr", "password": "une phrase de passe assez longue", "first_name": "Camille" })))
        .await;
    r.call(
        &a,
        "names",
        "PATCH",
        "/auth/me",
        Some(json!({ "first_name": "Alex" })),
    )
    .await;
    r.call(
        &a,
        "password",
        "POST",
        "/auth/password",
        Some(json!({ "current": "mot de passe test", "new": "une autre phrase de passe solide" })),
    )
    .await;
    r.call(&a, "tokens", "GET", "/tokens", None).await;
    let t = r
        .call(
            &a,
            "create token",
            "POST",
            "/tokens",
            Some(json!({ "name": "Claude" })),
        )
        .await;
    let tid = t["id"].as_str().unwrap();
    r.call(
        &a,
        "rename token",
        "PATCH",
        &format!("/tokens/{tid}"),
        Some(json!({ "name": "Agent" })),
    )
    .await;
    r.call(
        &a,
        "revoke token",
        "DELETE",
        &format!("/tokens/{tid}"),
        None,
    )
    .await;
    assert_eq!(
        pantrium_core::clock::today(chrono_tz::Europe::Paris),
        today,
        "the day changed during the test (midnight in Paris): run it again"
    );

    let got = serde_json::to_string_pretty(&r.out).unwrap() + "\n";
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/api_snapshot.json");
    if std::env::var_os("UPDATE_SNAPSHOT").is_some() {
        std::fs::write(path, &got).unwrap();
    }
    let want = std::fs::read_to_string(path).expect("run with UPDATE_SNAPSHOT=1 once");
    if got != want {
        let new = format!("{path}.new");
        std::fs::write(&new, &got).unwrap();
        let line = got
            .lines()
            .zip(want.lines())
            .position(|(g, w)| g != w)
            .unwrap_or(got.lines().count().min(want.lines().count()))
            + 1;
        panic!(
            "API responses changed from line {line}: compare {new} with api_snapshot.json; \
             if intended, run with UPDATE_SNAPSHOT=1 and review the diff"
        );
    }
}
