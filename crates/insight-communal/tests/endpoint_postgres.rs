//! PostgreSQL integration tests for the endpoint repository.

use chrono::{DateTime, Duration, Utc};
use insight_communal::persistence::{PostgresEndpointRepository, PostgresRoomRepository};
use insight_domain::endpoint::{
    AgentHeartbeat, AgentRegistration, BindingKind, CommandCompletion, CommandStatus,
    DirectoryUser, EndpointCommand, EndpointDevice, EndpointDeviceFilter, EndpointEvent,
    EndpointEventFilter, EndpointEventKind, EndpointPolicyPatch, EndpointRepository,
    EndpointRepositoryError, NewEndpointEvent, RoomSummary, ScreenshotFilter, ScreenshotKind,
    ScreenshotRecord,
};
use insight_domain::platform::Platform;
use insight_domain::ports::RoomRepository;
use insight_domain::room::{MonitorRoom, NewMonitorRoom};
use insight_shared::crypto::sha256_hex;
use serde_json::json;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

async fn test_pool() -> PgPool {
    let url = std::env::var("INSIGHT_TEST_DATABASE_URL")
        .expect("INSIGHT_TEST_DATABASE_URL must point to a migrated PostgreSQL database");
    PgPoolOptions::new()
        .max_connections(4)
        .connect(&url)
        .await
        .expect("test PostgreSQL database is reachable")
}

fn now(seconds: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(1_800_000_000 + seconds, 0).expect("valid timestamp")
}

fn registration(uid: &str) -> AgentRegistration {
    AgentRegistration {
        device_uid: uid.to_string(),
        hostname: "host-1".to_string(),
        os: "macos".to_string(),
        os_version: "15.2".to_string(),
        arch: "aarch64".to_string(),
        agent_version: "0.1.0".to_string(),
    }
}

#[ignore = "requires INSIGHT_TEST_DATABASE_URL with Liquibase migrations applied"]
#[tokio::test]
async fn endpoint_repository_round_trips_devices_events_screenshots_and_commands() {
    let pool = test_pool().await;
    let repository = PostgresEndpointRepository::new(pool.clone());
    let rooms = PostgresRoomRepository::new(pool);

    let brainid_user_id = format!("test-brainid-{}", Uuid::now_v7());
    let synced = repository
        .upsert_directory_users(
            &[DirectoryUser {
                brainid_user_id: brainid_user_id.clone(),
                username: format!("test-{}", Uuid::now_v7()),
                full_name: " ".to_string(),
                email: String::new(),
                phone: String::new(),
                department: String::new(),
                status: "active".to_string(),
            }],
            now(0),
        )
        .await
        .unwrap();
    assert_eq!(synced.len(), 1);
    let employee = synced[0].clone();
    assert_eq!(employee.brainid_user_id, brainid_user_id);
    assert_eq!(employee.name, employee.employee_number);
    assert_eq!(employee.department, None);
    assert_eq!(employee.email, None);
    assert_eq!(employee.phone, None);
    assert_eq!(employee.status.as_deref(), Some("active"));
    assert_eq!(
        repository.find_employee(employee.id).await.unwrap(),
        Some(employee.clone())
    );
    let updated = repository
        .upsert_directory_users(
            &[DirectoryUser {
                brainid_user_id: brainid_user_id.clone(),
                username: employee.employee_number.clone(),
                full_name: "Ada".to_string(),
                email: "ada@example.test".to_string(),
                phone: String::new(),
                department: "Eng".to_string(),
                status: "disabled".to_string(),
            }],
            now(1),
        )
        .await
        .unwrap();
    assert_eq!(updated.len(), 1);
    assert_eq!(updated[0].id, employee.id);
    assert_eq!(updated[0].created_at, now(0));
    assert_eq!(updated[0].updated_at, now(1));
    assert_eq!(updated[0].name, "Ada");
    assert_eq!(updated[0].email.as_deref(), Some("ada@example.test"));
    assert_eq!(updated[0].phone, None);
    assert_eq!(updated[0].department.as_deref(), Some("Eng"));
    assert_eq!(updated[0].status.as_deref(), Some("disabled"));

    let room = MonitorRoom::create(
        NewMonitorRoom::new(Platform::Douyin, format!("test-{}", Uuid::now_v7()), 30),
        now(0),
    )
    .unwrap();
    rooms.insert(&room).await.unwrap();
    assert_eq!(
        repository.find_room_summary(room.id).await.unwrap(),
        Some(RoomSummary {
            id: room.id,
            platform: "douyin".to_string(),
            platform_room_id: room.platform_room_id.clone(),
            display_name: room.display_name.clone(),
        })
    );

    let device_registration = registration(&format!("test-device-{}", Uuid::now_v7()))
        .validated()
        .unwrap();
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let token_hash = sha256_hex(token.as_bytes());
    let mut device = EndpointDevice::new(
        format!("SB-{:06X}", Uuid::new_v4().as_fields().0 & 0xFFFFFF),
        token_hash.clone(),
        &device_registration,
        now(0),
    );
    repository.insert_device(&device).await.unwrap();
    assert_eq!(
        repository
            .find_device_by_token_hash(&token_hash)
            .await
            .unwrap()
            .unwrap()
            .id,
        device.id
    );

    let second = EndpointDevice::new(
        "SB-FFFFFF".to_string(),
        sha256_hex(b"second-device-token"),
        &registration("test-device-second").validated().unwrap(),
        now(1),
    );
    repository.insert_device(&second).await.unwrap();

    assert!(
        repository
            .update_device_binding(device.id, Some(employee.id), None, now(2))
            .await
            .unwrap()
    );
    assert!(matches!(
        repository
            .update_device_binding(second.id, Some(employee.id), None, now(2))
            .await,
        Err(EndpointRepositoryError::EmployeeAlreadyBound)
    ));
    assert!(
        repository
            .update_device_binding(device.id, None, Some(room.id), now(3))
            .await
            .unwrap()
    );
    assert!(matches!(
        repository
            .update_device_binding(second.id, None, Some(room.id), now(3))
            .await,
        Err(EndpointRepositoryError::RoomAlreadyBound)
    ));
    let bound = repository
        .find_device_by_id(device.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(bound.binding().kind, BindingKind::Room);
    assert_eq!(bound.bound_room.unwrap().id, room.id);

    device
        .apply_heartbeat(
            AgentHeartbeat {
                status: Some("active".to_string()),
                local_ip: Some("10.0.0.2".to_string()),
                capture_enabled: Some(true),
                ..AgentHeartbeat::default()
            },
            now(4),
        )
        .unwrap();
    assert!(repository.update_device_heartbeat(&device).await.unwrap());
    let heartbeated = repository
        .find_device_by_id(device.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(heartbeated.status.as_str(), "active");
    assert_eq!(heartbeated.last_seen_at, Some(now(4)));

    device
        .apply_policy(
            EndpointPolicyPatch {
                capture_enabled: Some(false),
                ..EndpointPolicyPatch::default()
            },
            now(5),
        )
        .unwrap();
    assert!(repository.update_device_policy(&device).await.unwrap());
    let policied = repository
        .find_device_by_id(device.id)
        .await
        .unwrap()
        .unwrap();
    assert!(!policied.policy.capture_enabled);
    assert_eq!(policied.policy_revision, 2);

    let duplicate_number = format!("D-{}", Uuid::now_v7());
    assert!(
        repository
            .update_device_profile(device.id, Some("Desk"), Some(&duplicate_number), now(6))
            .await
            .unwrap()
    );
    assert!(matches!(
        repository
            .update_device_profile(second.id, None, Some(&duplicate_number), now(6))
            .await,
        Err(EndpointRepositoryError::DeviceNumberExists)
    ));
    assert_eq!(
        repository
            .find_device_by_id(device.id)
            .await
            .unwrap()
            .unwrap()
            .device_number
            .as_deref(),
        Some(duplicate_number.as_str())
    );

    let summary = repository
        .device_summary(now(4) - Duration::seconds(60), now(4) - Duration::hours(24))
        .await
        .unwrap();
    assert!(summary.total >= 2);
    assert!(summary.online >= 1);

    let event = EndpointEvent::create(
        device.id,
        NewEndpointEvent {
            event_id: "event-1".to_string(),
            kind: "dlp".to_string(),
            occurred_at: now(4).to_rfc3339(),
            app_name: Some("Terminal".to_string()),
            window_title: None,
            url: None,
            domain: None,
            pid: Some(42),
            process_name: None,
            file_path: None,
            severity: Some("high".to_string()),
            summary: "sensitive file".to_string(),
            details: json!({"path": "/tmp/secret.env"}),
        },
        now(4),
    )
    .unwrap();
    assert_eq!(
        repository
            .insert_events(std::slice::from_ref(&event))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        repository
            .insert_events(std::slice::from_ref(&event))
            .await
            .unwrap(),
        0
    );
    let listed_events = repository
        .list_events(
            device.id,
            &EndpointEventFilter {
                kind: Some(EndpointEventKind::Dlp),
                from: None,
                to: None,
            },
            20,
            0,
        )
        .await
        .unwrap();
    assert_eq!(listed_events.len(), 1);
    assert_eq!(listed_events[0].details, json!({"path": "/tmp/secret.env"}));

    let image = vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];
    let metadata = insight_domain::endpoint::ScreenshotMetadata {
        id: Uuid::now_v7(),
        device_id: device.id,
        frame_id: "frame-1".to_string(),
        kind: ScreenshotKind::RecordingFrame,
        recording_id: Some("rec-1".to_string()),
        captured_at: now(4),
        received_at: now(4),
        monitor: "primary".to_string(),
        width: 640,
        height: 480,
        mime_type: "image/jpeg".to_string(),
        visual_hash: "hash".to_string(),
        byte_size: image.len() as u32,
    };
    let record = ScreenshotRecord {
        metadata: metadata.clone(),
        image_data: image.clone(),
    };
    let (inserted, created) = repository
        .insert_screenshot_if_absent(&record)
        .await
        .unwrap();
    assert!(created);
    assert_eq!(inserted.id, metadata.id);
    let (existing, created) = repository
        .insert_screenshot_if_absent(&record)
        .await
        .unwrap();
    assert!(!created);
    assert_eq!(existing.id, metadata.id);
    let listed_shots = repository
        .list_screenshots(
            device.id,
            &ScreenshotFilter {
                kind: Some(ScreenshotKind::RecordingFrame),
                recording_id: Some("rec-1".to_string()),
            },
            20,
            0,
        )
        .await
        .unwrap();
    assert_eq!(listed_shots.len(), 1);
    let content = repository
        .find_screenshot_content(device.id, metadata.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(content.mime_type, "image/jpeg");
    assert_eq!(content.bytes, image);
    assert!(
        repository
            .find_screenshot_content(second.id, metadata.id)
            .await
            .unwrap()
            .is_none()
    );

    let command =
        EndpointCommand::create(device.id, "message", Some(json!({"text": "hello"})), now(7))
            .unwrap();
    repository.insert_command(&command).await.unwrap();
    assert_eq!(repository.count_commands(device.id).await.unwrap(), 1);
    let control = repository
        .poll_control(device.id, now(8))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(control.commands.len(), 1);
    assert_eq!(control.commands[0].status, CommandStatus::Delivered);
    assert_eq!(control.commands[0].delivered_at, Some(now(8)));
    assert!(
        repository
            .poll_control(device.id, now(9))
            .await
            .unwrap()
            .unwrap()
            .commands
            .is_empty()
    );
    assert_eq!(
        repository
            .complete_command(
                second.id,
                command.id,
                CommandStatus::Succeeded,
                Some(&json!({"ok": true})),
                now(10),
            )
            .await
            .unwrap(),
        CommandCompletion::NotFound
    );
    assert_eq!(
        repository
            .complete_command(
                device.id,
                command.id,
                CommandStatus::Succeeded,
                Some(&json!({"ok": true})),
                now(10),
            )
            .await
            .unwrap(),
        CommandCompletion::Completed
    );
    assert_eq!(
        repository
            .complete_command(device.id, command.id, CommandStatus::Failed, None, now(11),)
            .await
            .unwrap(),
        CommandCompletion::AlreadyCompleted
    );

    let filtered = repository
        .list_devices(
            &EndpointDeviceFilter {
                status: Some("active".to_string()),
                binding: Some(BindingKind::Room),
                search: Some("desk".to_string()),
            },
            20,
            0,
        )
        .await
        .unwrap();
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].id, device.id);

    assert!(
        repository
            .update_device_binding(device.id, Some(employee.id), None, now(12))
            .await
            .unwrap()
    );
    let bound = repository
        .find_device_by_id(device.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(bound.binding().kind, BindingKind::Employee);
    let summary = bound.bound_employee.unwrap();
    assert_eq!(summary.id, employee.id);
    assert_eq!(summary.brainid_user_id, employee.brainid_user_id);
    assert_eq!(summary.email.as_deref(), Some("ada@example.test"));
    assert_eq!(summary.status.as_deref(), Some("disabled"));
}
