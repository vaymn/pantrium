use pantrium_core::foods::ciqual;
use sqlx::PgPool;

/// Test data in the file format (values are made up).
const DATA: &str = "# source: Test Ciqual\n\
1\tRiz basmati, cuit\tcéréales\t130\t3\t28\t0,3\n\
2\tRiz, cru\tcéréales\t350\t7\t77\t1\n\
3\tŒuf, cru\toeufs\t140\t12,5\t0,5\t10\n\
4\tGâteau de riz\tdesserts\t-\t3\t20\t2\n\
5\tLait 100%_entier\tlaits\t65\t3\t5\t3,6\n";

fn names(f: &[ciqual::Food]) -> Vec<&str> {
    f.iter().map(|f| f.name.as_str()).collect()
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn load_and_search(pool: PgPool) {
    assert!(ciqual::load(&pool, DATA).await.unwrap());
    assert!(
        !ciqual::load(&pool, DATA).await.unwrap(),
        "same file: not reloaded"
    );
    assert_eq!(
        ciqual::source(&pool).await.unwrap().as_deref(),
        Some("Test Ciqual")
    );

    // Accents and case ignored; every word must appear.
    assert_eq!(
        names(&ciqual::search(&pool, "OEUF", 20).await.unwrap()),
        ["Œuf, cru"]
    );
    assert_eq!(
        names(&ciqual::search(&pool, "riz cuit", 20).await.unwrap()),
        ["Riz basmati, cuit"]
    );
    // Names starting with the query first, then shorter ones.
    assert_eq!(
        names(&ciqual::search(&pool, "riz", 20).await.unwrap()),
        ["Riz, cru", "Riz basmati, cuit", "Gâteau de riz"]
    );
    assert_eq!(ciqual::search(&pool, "riz", 1).await.unwrap().len(), 1);
    // Too short, wildcards taken literally.
    assert!(ciqual::search(&pool, "r", 20).await.unwrap().is_empty());
    assert!(ciqual::search(&pool, " ", 20).await.unwrap().is_empty());
    assert!(ciqual::search(&pool, "%%", 20).await.unwrap().is_empty());
    assert_eq!(
        names(&ciqual::search(&pool, "100%_", 20).await.unwrap()),
        ["Lait 100%_entier"]
    );

    let cake = ciqual::get(&pool, 4).await.unwrap();
    assert!(cake.incomplete);
    assert_eq!(cake.kcal, 4.0 * 3.0 + 4.0 * 20.0 + 9.0 * 2.0);

    // A file removing too many foods (empty, truncated) is refused: the data stays.
    assert!(!ciqual::load(&pool, "# source: \n").await.unwrap());
    let one = "# source: v2\n1\tRiz basmati, cuit\tcéréales\t131\t3\t28\t0,3\n";
    assert!(!ciqual::load(&pool, one).await.unwrap());
    assert_eq!(ciqual::get(&pool, 1).await.unwrap().kcal, 130.0);
    assert_eq!(
        ciqual::source(&pool).await.unwrap().as_deref(),
        Some("Test Ciqual")
    );
    // A new file replaces the data: changed values, a removed food gone (1 of 5 is allowed).
    let v2 = DATA
        .replace("# source: Test Ciqual", "# source: v2")
        .replace("\t130\t", "\t131\t")
        .replace("2\tRiz, cru\tcéréales\t350\t7\t77\t1\n", "");
    assert!(ciqual::load(&pool, &v2).await.unwrap());
    assert_eq!(ciqual::get(&pool, 1).await.unwrap().kcal, 131.0);
    assert!(ciqual::get(&pool, 2).await.is_err());
    assert_eq!(ciqual::source(&pool).await.unwrap().as_deref(), Some("v2"));
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn embedded_data_loads(pool: PgPool) {
    ciqual::sync(&pool).await.unwrap();
    assert!(!ciqual::sync(&pool).await.unwrap());
}
