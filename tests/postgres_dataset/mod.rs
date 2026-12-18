mod api;
mod catalog;
mod constraints;
mod harness;
mod migration;

use std::path::Path;

use api::Server;
use harness::Harness;

/// Chạy seed, nâng cấp, kiểm tra ràng buộc, nhập/xuất và đối chiếu HTTP.
pub(super) async fn run(repo: &Path) {
    let migrations = repo.join("migrations");
    let (h, mut db) = Harness::open(repo).await;
    let pre_seed = migration::stage_pre_seed(&migrations, h.scratch.path());
    let data = migration::check_fresh(&h, &mut db, &migrations, &pre_seed).await;
    let v1 = harness::source(&data.join("v1"), migration::V1_FILES, [63, 696, 10035]);
    let v2 = harness::source(&data.join("v2"), migration::V2_FILES, [34, 3321]);
    migration::check_upgrade(&h, &mut db, &migrations, &pre_seed).await;
    constraints::check_constraints(&mut db).await;

    let mut server = Server::start_with_config(&h, 300, 50).await;
    server.check_migrated_fixture().await;
    catalog::check_failed_import(&h, &mut db, &v1, &v2).await;
    h.catalog("import-all", &data, 0).await;
    migration::assert_database(&mut db, &v1, &v2).await;
    server.wait_for_import().await;
    server.check_catalogs(&v1, &v2).await;
    let mut sql_server = Server::start_with_config(&h, 0, 0).await;
    server.check_snapshot_parity(&mut sql_server).await;
    server.stop().await;
    sql_server.stop().await;
    constraints::check_slug_updates(&mut db).await;
    catalog::check_export(&h, &v1, &v2).await;
}
