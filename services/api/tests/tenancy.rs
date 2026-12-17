//! Row-Level Security as seen through the API's database role.

mod common;

use api::db;
use common::TestEnv;

#[tokio::test]
async fn scoped_transaction_hides_other_schools() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let a = env.seed_school("SMA Alpha").await;
    let b = env.seed_school("SMA Beta").await;
    let (ua, _) = env.seed_user("Guru A", true).await;
    let (ub, _) = env.seed_user("Guru B", true).await;
    env.add_membership(a, ua, "teacher", "active").await;
    env.add_membership(b, ub, "teacher", "active").await;

    let mut tx = db::scoped(&env.state.db, Some(ua), Some(a)).await.unwrap();
    let foreign: i64 =
        sqlx::query_scalar("SELECT count(*) FROM school_memberships WHERE school_id = $1")
            .bind(b)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    let own: i64 =
        sqlx::query_scalar("SELECT count(*) FROM school_memberships WHERE school_id = $1")
            .bind(a)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    tx.rollback().await.unwrap();

    assert_eq!((foreign, own), (0, 1));
}

#[tokio::test]
async fn settings_do_not_leak_to_the_next_transaction() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let a = env.seed_school("SMA Gamma").await;
    let (ua, _) = env.seed_user("Guru G", true).await;
    env.add_membership(a, ua, "teacher", "active").await;

    let tx = db::scoped(&env.state.db, Some(ua), Some(a)).await.unwrap();
    tx.commit().await.unwrap();

    // Same pool, no scope: the previous tenant must not be visible.
    let visible: i64 =
        sqlx::query_scalar("SELECT count(*) FROM school_memberships WHERE school_id = $1")
            .bind(a)
            .fetch_one(&env.state.db)
            .await
            .unwrap();
    assert_eq!(visible, 0);
}

#[tokio::test]
async fn api_role_cannot_read_password_hashes() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (ua, _) = env.seed_user("Guru P", true).await;

    let mut tx = db::scoped(&env.state.db, Some(ua), None).await.unwrap();
    let res = sqlx::query_scalar::<_, String>("SELECT password FROM users WHERE id = $1")
        .bind(ua)
        .fetch_one(&mut *tx)
        .await;
    assert!(
        res.is_err(),
        "password column must not be granted to app_api"
    );
}
