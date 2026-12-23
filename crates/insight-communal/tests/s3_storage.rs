//! Ignored integration test for the S3-compatible (Qiniu Kodo-style) storage provider.

use insight_communal::recording::OpenDalRecordingStorage;
use insight_domain::ports::RecordingStorage;
use insight_shared::config::{StorageProvider, StorageSettings};
use uuid::Uuid;

#[ignore = "requires INSIGHT_TEST_S3_ENDPOINT and a pre-created test bucket on disposable S3-compatible storage"]
#[tokio::test]
async fn s3_compatible_storage_round_trips_generated_object_keys() {
    let endpoint = std::env::var("INSIGHT_TEST_S3_ENDPOINT").expect("S3 endpoint is set");
    let bucket = std::env::var("INSIGHT_TEST_S3_BUCKET").expect("S3 bucket is set");
    let region =
        std::env::var("INSIGHT_TEST_S3_REGION").unwrap_or_else(|_| "us-east-1".to_string());
    let access_key_id =
        std::env::var("INSIGHT_TEST_S3_ACCESS_KEY_ID").expect("S3 access key is set");
    let secret_access_key =
        std::env::var("INSIGHT_TEST_S3_SECRET_ACCESS_KEY").expect("S3 secret is set");
    let settings = StorageSettings {
        provider: StorageProvider::S3,
        bucket,
        endpoint,
        region,
        access_key_id,
        secret_access_key,
        ..StorageSettings::default()
    };
    let storage = OpenDalRecordingStorage::from_settings(&settings).unwrap();
    let key = format!("recordings/test/{}.ts", Uuid::now_v7());
    storage.put_bytes(&key, b"s3-video".to_vec()).await.unwrap();
    assert_eq!(
        storage.get_bytes(&key).await.unwrap(),
        Some(b"s3-video".to_vec())
    );
    let missing = format!("recordings/test/missing-{}.ts", Uuid::now_v7());
    assert_eq!(storage.get_bytes(&missing).await.unwrap(), None);
    storage.delete_bytes(&key).await.unwrap();
    assert_eq!(storage.get_bytes(&key).await.unwrap(), None);
    storage.delete_bytes(&key).await.unwrap();
}
