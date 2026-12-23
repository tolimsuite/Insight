mod common;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;

use insight_application::analytics::LiveFrameSourceFactory;
use insight_communal::analytics::FfmpegLiveFrameSampler;
use uuid::Uuid;

use common::generate_mpegts_fixture;

fn serve_once(path: &Path) -> (String, std::thread::JoinHandle<()>) {
    let bytes = std::fs::read(path).expect("read media fixture");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind local media server");
    let address = listener.local_addr().expect("local media server address");
    let server = std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut request = [0_u8; 4096];
        let _ = stream.read(&mut request);
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: video/mp2t\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            bytes.len()
        );
        if stream.write_all(header.as_bytes()).is_ok() {
            let _ = stream.write_all(&bytes);
        }
    });
    (format!("http://{address}/fixture.ts"), server)
}

#[tokio::test]
async fn ffmpeg_next_live_sampler_decodes_an_http_stream_fixture() {
    let root = std::env::temp_dir().join(format!("insight-live-next-{}", Uuid::now_v7()));
    std::fs::create_dir_all(&root).expect("test temp directory");
    let fixture = root.join("live.ts");
    generate_mpegts_fixture(&fixture, 320, 240, 10, 4, None).expect("generate live fixture");
    let (url, server) = serve_once(&fixture);
    let sampler = FfmpegLiveFrameSampler::new();
    let mut source =
        tokio::time::timeout(std::time::Duration::from_secs(10), sampler.open(&url, 1))
            .await
            .expect("live sampler open timed out")
            .expect("live sampler opens HTTP stream");
    let frame = tokio::time::timeout(std::time::Duration::from_secs(10), source.next_frame())
        .await
        .expect("live sampler frame timed out")
        .expect("live sampler decodes");
    let frame = frame.expect("live sampler produced a frame");
    assert_eq!((frame.width, frame.height), (320, 240));
    assert_eq!(frame.rgb.len(), 320 * 240 * 3);
    assert!(frame.rgb.iter().any(|byte| *byte != 0));
    drop(source);
    let _ = server.join();
    let _ = std::fs::remove_dir_all(&root);
}
