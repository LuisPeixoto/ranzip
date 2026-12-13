//! Images shown to models are kept by hash (ADR-0107): refused when they are not what they say, kept once, and given back checked.

use ranzip_core::{ExecutionRepository, Image, StoredImage, TenantId, Timestamp, sample_png};
use ranzip_store::SqliteRepository;

fn tenant() -> TenantId {
    TenantId::local()
}

#[tokio::test]
async fn an_image_is_kept_by_its_hash_and_comes_back_whole() {
    let repo = SqliteRepository::open_in_memory().unwrap();
    let image = Image::read(sample_png()).unwrap();
    repo.put_image(&tenant(), image.stored(), Timestamp(1_000)).await.unwrap();
    repo.put_image(&tenant(), image.stored(), Timestamp(2_000)).await.unwrap();
    let back = repo.image(&tenant(), &image.hash()).await.unwrap().expect("it is kept");
    assert_eq!(back.bytes, sample_png());
    assert_eq!(back.mime, "image/png");
}

#[tokio::test]
async fn what_is_not_an_image_or_does_not_match_its_name_is_refused() {
    let repo = SqliteRepository::open_in_memory().unwrap();
    let image = Image::read(sample_png()).unwrap();
    let wrong_name = StoredImage { hash: "0".repeat(64), ..image.stored() };
    assert!(repo.put_image(&tenant(), wrong_name, Timestamp(1)).await.is_err());
    let not_an_image =
        StoredImage { hash: "1".repeat(64), mime: "image/png".into(), bytes: b"<svg onload=1>".to_vec() };
    assert!(repo.put_image(&tenant(), not_an_image, Timestamp(1)).await.is_err());
}

#[tokio::test]
async fn a_name_that_is_not_a_hash_finds_nothing_and_another_tenant_sees_nothing() {
    let repo = SqliteRepository::open_in_memory().unwrap();
    let image = Image::read(sample_png()).unwrap();
    repo.put_image(&tenant(), image.stored(), Timestamp(1)).await.unwrap();
    assert!(repo.image(&tenant(), "../../etc/passwd").await.unwrap().is_none());
    assert!(repo.image(&TenantId::new("other").unwrap(), &image.hash()).await.unwrap().is_none());
}

#[tokio::test]
async fn an_image_unused_for_six_months_is_dropped_when_another_is_added() {
    let repo = SqliteRepository::open_in_memory().unwrap();
    let old = Image::read(sample_png()).unwrap();
    repo.put_image(&tenant(), old.stored(), Timestamp(1_000)).await.unwrap();
    let mut other = sample_png();
    // Another PNG: one more chunk before the end changes the bytes and the hash.
    let end = other.len() - 12;
    other.splice(end..end, [0, 0, 0, 0, b't', b'E', b'X', b't', 0, 0, 0, 0]);
    let newer = Image::read(other).unwrap();
    repo.put_image(&tenant(), newer.stored(), Timestamp(1_000 + 181 * 24 * 3600 * 1000)).await.unwrap();
    assert!(repo.image(&tenant(), &old.hash()).await.unwrap().is_none());
    assert!(repo.image(&tenant(), &newer.hash()).await.unwrap().is_some());
}
