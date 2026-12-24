//! `cargo xtask dev screen`: the screen functions of Phase 4 against a real agent.

use anyhow::{ensure, Context, Result};
use linor_core::proto::{
    DemoArgs, DemoMode, DemoStartArgs, LessonClaimArgs, ThumbArgs, ThumbEvent, ViewArgs,
};
use linor_core::screen::Frame;
use linor_core::time::now_ms;
use linor_net::frame::{read_bin, read_json, write_json};
use linor_net::rpc::RpcClient;
use linor_net::tiles::{read_tile_frame, write_tile_frame, TileSender, TileStore};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(15);

/// Writes `thumb.jpg` and prints one line about each function.
pub async fn run(rpc: &RpcClient, out: &Path, demo_s: u64) -> Result<()> {
    fs::create_dir_all(out)?;
    let claim = LessonClaimArgs {
        order: None,
        class: None,
        lesson_id: Uuid::new_v4(),
        owner_name: "Dev Teacher".into(),
        force: false,
    };
    rpc.call::<Value>("lesson.claim", &claim).await?;
    tokio::time::timeout(WAIT, thumb(rpc, out))
        .await
        .context("no small picture")??;
    tokio::time::timeout(WAIT, view(rpc))
        .await
        .context("no view")??;
    demo(rpc, demo_s).await
}

async fn thumb(rpc: &RpcClient, out: &Path) -> Result<()> {
    let args = ThumbArgs {
        interval_ms: 500,
        max_w: 320,
        quality: 60,
    };
    let start = Instant::now();
    let (_, _send, mut recv) = rpc.open_stream::<Value>("screen.thumb", &args).await?;
    loop {
        if let ThumbEvent::Frame(frame) = read_json(&mut recv).await? {
            let jpeg = read_bin(&mut recv).await?;
            let (w, h, bytes, ms) = (frame.w, frame.h, jpeg.len(), start.elapsed().as_millis());
            println!("thumb: {w}x{h} {bytes} bytes {ms} ms");
            return Ok(fs::write(out.join("thumb.jpg"), jpeg)?);
        }
    }
}

async fn view(rpc: &RpcClient) -> Result<()> {
    let args = ViewArgs {
        max_w: 1920,
        fps: 5,
        quality: 75,
    };
    let start = Instant::now();
    let (_, mut send, mut recv) = rpc.open_stream::<Value>("screen.view", &args).await?;
    let first = read_tile_frame(&mut recv).await?;
    let head = &first.header;
    ensure!(head.full, "the first frame is not complete");
    let (w, h, n, bytes) = (head.w, head.h, head.n, first.bytes());
    println!(
        "view: {w}x{h} {n} tiles {bytes} bytes {} ms",
        start.elapsed().as_millis()
    );
    write_json(&mut send, &json!({"cmd": "refresh"})).await?;
    while !read_tile_frame(&mut recv).await?.header.full {}
    println!("refresh: complete");
    send.finish()?;
    Ok(())
}

/// Shows moving colours in a window of the student.
async fn demo(rpc: &RpcClient, seconds: u64) -> Result<()> {
    let (w, h) = (1280, 720);
    let id = DemoArgs {
        demo_id: Uuid::new_v4(),
    };
    let start = DemoStartArgs {
        demo_id: id.demo_id,
        mode: DemoMode::Window,
        w,
        h,
    };
    rpc.call::<Value>("demo.start", &start).await?;
    let (mut send, _recv) = rpc.connection().open_bi().await?;
    let request = json!({"id": Uuid::new_v4(), "op": "demo.frames", "args": id});
    write_json(&mut send, &request).await?;
    let (mut store, mut sender) = (TileStore::default(), TileSender::default());
    let mut frames = 0;
    for step in 0..seconds * 5 {
        let bgra = (0..h)
            .flat_map(|y| {
                (0..w).flat_map(move |x| {
                    let stripe = (u64::from(x) / 160 + step) % 8 * 32;
                    [stripe.to_le_bytes()[0], y.to_le_bytes()[0], 200, 0]
                })
            })
            .collect();
        store.update(&Frame { w, h, bgra }, (640, 360), now_ms(), 70)?;
        if let Some(frame) = sender.next_frame(&store) {
            write_tile_frame(&mut send, &frame).await?;
            frames += 1;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    send.finish()?;
    rpc.call::<Value>("demo.stop", &id).await?;
    println!("demo: {frames} frames");
    Ok(())
}
