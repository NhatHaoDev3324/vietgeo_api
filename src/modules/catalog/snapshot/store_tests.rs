use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use super::super::model::{Catalog, Locale};
use super::{SnapshotRow, SnapshotStore, tests::sample_rows};

fn sample_load(
    loads: &AtomicUsize,
) -> impl Fn(Locale) -> std::future::Ready<Result<Vec<SnapshotRow>, sqlx::Error>> {
    move |_: Locale| {
        loads.fetch_add(1, Ordering::SeqCst);
        std::future::ready(Ok(sample_rows()))
    }
}

#[tokio::test(start_paused = true)]
async fn ttl_zero_bypasses_everything() {
    let store = SnapshotStore::new(Duration::ZERO, Duration::from_secs(60));
    let result = store
        .get(
            Catalog::Current,
            Locale::Vn,
            || async { panic!("TTL=0 không được gọi generation") },
            |_| async { panic!("TTL=0 không được gọi load") },
        )
        .await
        .unwrap();
    assert!(result.is_none());
}

#[tokio::test(start_paused = true)]
async fn refresh_interval_serves_without_database() {
    let store = SnapshotStore::new(Duration::from_secs(3600), Duration::from_secs(60));
    let loads = AtomicUsize::new(0);
    let load = sample_load(&loads);

    let first = store
        .get(
            Catalog::Current,
            Locale::Vn,
            || std::future::ready(Ok(Some(1i64))),
            &load,
        )
        .await
        .unwrap()
        .expect("lần đầu phải có snapshot");

    // Trong cửa sổ refresh: không chạm DB, trả nguyên Arc cũ.
    let second = store
        .get(
            Catalog::Current,
            Locale::Vn,
            || async { panic!("refresh interval không được hỏi generation") },
            |_| async { panic!("refresh interval không được nạp lại") },
        )
        .await
        .unwrap()
        .expect("phải có snapshot");
    assert!(Arc::ptr_eq(&first, &second));
    // Cả hai locale được nạp một lần cho lần làm mới duy nhất đó.
    assert_eq!(loads.load(Ordering::SeqCst), 2);

    // Locale còn lại cũng dùng chung lần nạp đó.
    let en = store
        .get(
            Catalog::Current,
            Locale::En,
            || std::future::ready(Ok(Some(1i64))),
            &load,
        )
        .await
        .unwrap()
        .expect("locale en phải có snapshot");
    assert!(!Arc::ptr_eq(&first, &en));
    assert_eq!(loads.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn generation_change_reloads_both_locales_atomically() {
    let store = SnapshotStore::new(Duration::from_secs(3600), Duration::ZERO);
    let loads = AtomicUsize::new(0);
    let load = sample_load(&loads);

    let first = store
        .get(
            Catalog::Historical,
            Locale::Vn,
            || std::future::ready(Ok(Some(1i64))),
            &load,
        )
        .await
        .unwrap()
        .unwrap();

    // Generation đổi: nạp lại cả hai locale (cùng locale để so Arc ở dưới).
    let second = store
        .get(
            Catalog::Historical,
            Locale::Vn,
            || std::future::ready(Ok(Some(2i64))),
            &load,
        )
        .await
        .unwrap()
        .unwrap();
    assert!(!Arc::ptr_eq(&first, &second));
    assert_eq!(loads.load(Ordering::SeqCst), 4);

    // Không đổi generation (vẫn 2), không hết TTL: không nạp lại, trả nguyên Arc.
    let third = store
        .get(
            Catalog::Historical,
            Locale::Vn,
            || std::future::ready(Ok(Some(2i64))),
            |_| async { panic!("generation không đổi thì không nạp lại") },
        )
        .await
        .unwrap()
        .unwrap();
    assert!(Arc::ptr_eq(&second, &third));
    assert_eq!(loads.load(Ordering::SeqCst), 4);
}

#[tokio::test(start_paused = true)]
async fn ttl_expiry_reloads_even_when_generation_is_unchanged() {
    let store = SnapshotStore::new(Duration::from_secs(10), Duration::ZERO);
    let loads = AtomicUsize::new(0);
    let load = sample_load(&loads);

    store
        .get(
            Catalog::Current,
            Locale::Vn,
            || std::future::ready(Ok(Some(1i64))),
            &load,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loads.load(Ordering::SeqCst), 2);

    // Hết TTL: nạp lại dù generation không đổi.
    tokio::time::advance(Duration::from_secs(10)).await;
    store
        .get(
            Catalog::Current,
            Locale::Vn,
            || std::future::ready(Ok(Some(1i64))),
            &load,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loads.load(Ordering::SeqCst), 4);
}

#[tokio::test(start_paused = true)]
async fn refresh_expiry_reuses_snapshot_when_generation_unchanged() {
    let store = SnapshotStore::new(Duration::from_secs(3600), Duration::from_secs(10));
    let loads = AtomicUsize::new(0);
    let load = sample_load(&loads);
    let generations = AtomicUsize::new(0);

    store
        .get(
            Catalog::Current,
            Locale::Vn,
            || std::future::ready(Ok(Some(1i64))),
            &load,
        )
        .await
        .unwrap()
        .unwrap();

    // Hết refresh interval: hỏi generation một lần; không đổi thì chỉ
    // làm mới thời điểm kiểm tra, không nạp lại.
    tokio::time::advance(Duration::from_secs(10)).await;
    store
        .get(
            Catalog::Current,
            Locale::Vn,
            || {
                generations.fetch_add(1, Ordering::SeqCst);
                std::future::ready(Ok(Some(1i64)))
            },
            |_| async { panic!("generation không đổi thì không nạp lại") },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(generations.load(Ordering::SeqCst), 1);
    assert_eq!(loads.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn concurrent_requests_singleflight_the_reload() {
    let store = SnapshotStore::new(Duration::from_secs(3600), Duration::ZERO);
    let loads = AtomicUsize::new(0);
    let load = sample_load(&loads);

    let generation = || std::future::ready(Ok(Some(1i64)));
    let first = store
        .get(Catalog::Current, Locale::Vn, &generation, &load)
        .await
        .unwrap()
        .unwrap();

    // Nhiều request đồng thời cùng dataset: chỉ một lần nạp.
    let results = tokio::join!(
        store.get(Catalog::Current, Locale::Vn, &generation, &load),
        store.get(Catalog::Current, Locale::En, &generation, &load),
    );
    let second = results.0.as_ref().unwrap().as_ref().unwrap();
    // Yêu cầu En cũng dùng chung lần nạp đó: trả snapshot và không gây reload.
    assert!(results.1.as_ref().unwrap().is_some());
    // Vn trả lại nguyên Arc cũ (chứng minh singleflight, không nạp trùng).
    assert!(Arc::ptr_eq(&first, second));
    assert_eq!(loads.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn load_error_never_serves_stale_snapshot() {
    let store = SnapshotStore::new(Duration::from_secs(3600), Duration::from_secs(60));

    let first = store
        .get(
            Catalog::Current,
            Locale::Vn,
            || std::future::ready(Ok(Some(1i64))),
            |_| std::future::ready(Ok(sample_rows())),
        )
        .await
        .unwrap()
        .unwrap();
    assert!(!first.is_empty());

    // Hết TTL, generation đổi và load lỗi: phải trả lỗi, không trả cache cũ.
    tokio::time::advance(Duration::from_secs(60)).await;
    let error = store
        .get(
            Catalog::Current,
            Locale::Vn,
            || std::future::ready(Ok(Some(2i64))),
            |_| std::future::ready(Err(sqlx::Error::PoolClosed)),
        )
        .await;
    assert!(
        error.is_err(),
        "lỗi nạp phải propagates, không phục vụ cache cũ"
    );

    // Lỗi generation cũng propagates.
    let error = store
        .get(
            Catalog::Current,
            Locale::Vn,
            || std::future::ready(Err(sqlx::Error::PoolClosed)),
            |_| std::future::ready(Ok(sample_rows())),
        )
        .await;
    assert!(error.is_err());
}

#[tokio::test(start_paused = true)]
async fn datasets_are_independent_entries() {
    let store = SnapshotStore::new(Duration::from_secs(3600), Duration::ZERO);
    let loads = AtomicUsize::new(0);
    let load = sample_load(&loads);
    let generation = || std::future::ready(Ok(Some(1i64)));

    store
        .get(Catalog::Historical, Locale::Vn, &generation, &load)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loads.load(Ordering::SeqCst), 2);

    // Catalog khác là entry riêng: phải nạp lại lần nữa.
    store
        .get(Catalog::Current, Locale::Vn, &generation, &load)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loads.load(Ordering::SeqCst), 4);
}
