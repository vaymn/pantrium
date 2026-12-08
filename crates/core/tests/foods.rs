use pantrium_core::foods;
use sqlx::PgPool;

/// Test data in the file format (values are made up).
const DATA: &str = "# source: Test Ciqual\n\
1\tRiz basmati, cuit\tcéréales\t130\t3\t28\t0,3\n\
2\tRiz, cru\tcéréales\t350\t7\t77\t1\n\
3\tŒuf, cru\toeufs\t140\t12,5\t0,5\t10\n\
4\tGâteau de riz\tdesserts\t-\t3\t20\t2\n\
5\tLait 100%_entier\tlaits\t65\t3\t5\t3,6\n";

fn names(f: &[foods::Food]) -> Vec<&str> {
    f.iter().map(|f| f.name.as_str()).collect()
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn load_and_search(pool: PgPool) {
    assert!(foods::load(&pool, DATA).await.unwrap());
    assert!(
        !foods::load(&pool, DATA).await.unwrap(),
        "same file: not reloaded"
    );
    assert_eq!(
        foods::source(&pool).await.unwrap().as_deref(),
        Some("Test Ciqual")
    );

    // Accents and case ignored; every word must appear.
    assert_eq!(
        names(&foods::search(&pool, "OEUF", 20).await.unwrap()),
        ["Œuf, cru"]
    );
    assert_eq!(
        names(&foods::search(&pool, "riz cuit", 20).await.unwrap()),
        ["Riz basmati, cuit"]
    );
    // Names starting with the query first, then shorter ones.
    assert_eq!(
        names(&foods::search(&pool, "riz", 20).await.unwrap()),
        ["Riz, cru", "Riz basmati, cuit", "Gâteau de riz"]
    );
    assert_eq!(foods::search(&pool, "riz", 1).await.unwrap().len(), 1);
    // Too short, wildcards taken literally.
    assert!(foods::search(&pool, "r", 20).await.unwrap().is_empty());
    assert!(foods::search(&pool, " ", 20).await.unwrap().is_empty());
    assert!(foods::search(&pool, "%%", 20).await.unwrap().is_empty());
    assert_eq!(
        names(&foods::search(&pool, "100%_", 20).await.unwrap()),
        ["Lait 100%_entier"]
    );

    let cake = foods::get(&pool, 4).await.unwrap();
    assert!(cake.incomplete);
    assert_eq!(cake.kcal, 4.0 * 3.0 + 4.0 * 20.0 + 9.0 * 2.0);

    // A file removing too many foods (empty, truncated) is refused: the data stays.
    assert!(!foods::load(&pool, "# source: \n").await.unwrap());
    let one = "# source: v2\n1\tRiz basmati, cuit\tcéréales\t131\t3\t28\t0,3\n";
    assert!(!foods::load(&pool, one).await.unwrap());
    assert_eq!(foods::get(&pool, 1).await.unwrap().kcal, 130.0);
    assert_eq!(
        foods::source(&pool).await.unwrap().as_deref(),
        Some("Test Ciqual")
    );
    // A new file replaces the data: changed values, a removed food gone (1 of 5 is allowed).
    let v2 = DATA
        .replace("# source: Test Ciqual", "# source: v2")
        .replace("\t130\t", "\t131\t")
        .replace("2\tRiz, cru\tcéréales\t350\t7\t77\t1\n", "");
    assert!(foods::load(&pool, &v2).await.unwrap());
    assert_eq!(foods::get(&pool, 1).await.unwrap().kcal, 131.0);
    assert!(foods::get(&pool, 2).await.is_err());
    assert_eq!(foods::source(&pool).await.unwrap().as_deref(), Some("v2"));
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn embedded_data_loads(pool: PgPool) {
    foods::sync(&pool).await.unwrap();
    assert!(!foods::sync(&pool).await.unwrap());
}

mod from_food {
    use pantrium_core::ingredients::{self, IngredientPatch, NewIngredientFromFood, Unit};
    use pantrium_core::{foods, users, Error};
    use sqlx::PgPool;

    fn req(food_id: i32) -> NewIngredientFromFood {
        NewIngredientFromFood {
            food_id,
            name: None,
            unit: Unit::G,
            piece_grams: None,
        }
    }

    #[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
    async fn copies_values_and_reuses_names(pool: PgPool) {
        foods::load(&pool, super::DATA).await.unwrap();
        let u = users::ensure_user(&pool, "a@exemple.fr").await.unwrap();
        let other = pantrium_core::auth::set_password(&pool, "b@exemple.fr", "mot de passe long b")
            .await
            .unwrap();

        let riz = ingredients::create_from_food(&pool, u, req(1))
            .await
            .unwrap();
        assert_eq!(riz.name, "Riz basmati, cuit");
        assert_eq!(
            (riz.unit, riz.kcal, riz.protein, riz.carbs, riz.fat),
            (Unit::G, 130.0, 3.0, 28.0, 0.3)
        );
        assert_eq!(riz.food.as_ref().unwrap().name, "Riz basmati, cuit");

        // Same name (ignoring case/accents): the existing one, no duplicate.
        let again = ingredients::create_from_food(
            &pool,
            u,
            NewIngredientFromFood {
                name: Some("RIZ BASMATI, CUIT".into()),
                ..req(2)
            },
        )
        .await
        .unwrap();
        assert_eq!(again.id, riz.id);
        assert_eq!(ingredients::list(&pool, u).await.unwrap().len(), 1);
        // Another user gets their own copy.
        let theirs = ingredients::create_from_food(&pool, other, req(1))
            .await
            .unwrap();
        assert_ne!(theirs.id, riz.id);

        // By piece: 50 g egg = half the per-100 g values.
        let oeuf = ingredients::create_from_food(
            &pool,
            u,
            NewIngredientFromFood {
                unit: Unit::Piece,
                piece_grams: Some(50.0),
                name: Some("Œuf".into()),
                ..req(3)
            },
        )
        .await
        .unwrap();
        assert_eq!((oeuf.kcal, oeuf.protein, oeuf.fat), (70.0, 6.25, 5.0));
        assert_eq!(oeuf.piece_grams, Some(50.0));
        for bad in [
            NewIngredientFromFood {
                unit: Unit::Piece,
                ..req(3)
            },
            NewIngredientFromFood {
                piece_grams: Some(50.0),
                name: Some("x".into()),
                ..req(3)
            },
            NewIngredientFromFood {
                unit: Unit::Piece,
                piece_grams: Some(0.0),
                name: Some("y".into()),
                ..req(3)
            },
            req(999),
        ] {
            assert!(matches!(
                ingredients::create_from_food(&pool, u, bad).await,
                Err(Error::Validation(_))
            ));
        }

        // Saving unchanged values (forms send every field) keeps the link.
        let same = IngredientPatch {
            name: Some("Riz".into()),
            kcal: Some(130.0),
            unit: Some(Unit::G),
            ..Default::default()
        };
        assert!(ingredients::update(&pool, u, riz.id, same)
            .await
            .unwrap()
            .food
            .is_some());
        assert_eq!(
            ingredients::refresh_from_food(&pool, u, oeuf.id)
                .await
                .unwrap()
                .kcal,
            70.0
        );
        assert!(
            ingredients::refresh_from_food(&pool, other, riz.id)
                .await
                .is_err(),
            "other user's ingredient"
        );
        // Values edited by hand are the user's: the link goes; the food is untouched.
        let edited = ingredients::update(
            &pool,
            u,
            riz.id,
            IngredientPatch {
                kcal: Some(140.0),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(edited.kcal, 140.0);
        assert!(edited.food.is_none());
        assert_eq!(foods::get(&pool, 1).await.unwrap().kcal, 130.0);
        assert!(matches!(
            ingredients::refresh_from_food(&pool, u, riz.id).await,
            Err(Error::Validation(_))
        ));
        // Same name, another unit: refused instead of reusing it.
        let pieces = NewIngredientFromFood {
            unit: Unit::Piece,
            piece_grams: Some(30.0),
            name: Some("riz".into()),
            ..req(2)
        };
        assert!(matches!(
            ingredients::create_from_food(&pool, u, pieces).await,
            Err(Error::Validation(_))
        ));

        // A new data file without the food: the link goes, the values stay.
        foods::load(
            &pool,
            &super::DATA.replace("1\tRiz basmati, cuit\tcéréales\t130\t3\t28\t0,3\n", ""),
        )
        .await
        .unwrap();
        // The other user's copy was still linked: it loses the link, keeps its values.
        let theirs = ingredients::get(&pool, other, theirs.id).await.unwrap();
        assert!(theirs.food.is_none());
        assert_eq!(theirs.kcal, 130.0);
        assert!(matches!(
            ingredients::refresh_from_food(&pool, other, theirs.id).await,
            Err(Error::Validation(_))
        ));

        // Changing the unit drops the piece weight.
        let g = ingredients::update(
            &pool,
            u,
            oeuf.id,
            IngredientPatch {
                unit: Some(Unit::G),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(g.piece_grams, None);
    }
}
