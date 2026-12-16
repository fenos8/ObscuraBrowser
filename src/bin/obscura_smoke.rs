#![allow(dead_code)]

#[path = "../cdp.rs"]
mod cdp;
#[path = "../engine.rs"]
mod engine;

use anyhow::{bail, ensure, Context, Result};
use cdp::{CdpClient, CdpCommand, CdpEvent};
use engine::{EngineEvent, EngineSupervisor};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

fn main() -> Result<()> {
    let executable = std::env::var_os("OBSCURA_EXE")
        .map(PathBuf::from)
        .context("OBSCURA_EXE must point to the verified obscura.exe runtime")?;
    let engine = EngineSupervisor::start(executable).context("Failed to create Obscura supervisor thread")?;
    let startup_deadline = Instant::now() + Duration::from_secs(60);

    let websocket_url = loop {
        if let Some(event) = engine.try_event() {
            match event {
                EngineEvent::Ready { websocket_url } => break websocket_url,
                EngineEvent::Failed { reason } => bail!("Obscura failed to start: {reason}"),
                EngineEvent::Stopped => bail!("Obscura stopped before becoming ready"),
            }
        }
        ensure!(
            Instant::now() < startup_deadline,
            "Timed out waiting for the Obscura ready file"
        );
        thread::sleep(Duration::from_millis(50));
    };

    let client = CdpClient::connect(websocket_url).context("Failed to create CDP worker thread")?;
    client.send(CdpCommand::Navigate("https://example.com".to_owned()));

    let navigation_deadline = Instant::now() + Duration::from_secs(60);
    let mut connected = false;
    let mut page_loaded = false;
    let mut rendered_frame = false;

    while Instant::now() < navigation_deadline {
        while let Some(event) = client.try_event() {
            match event {
                CdpEvent::Connected => connected = true,
                CdpEvent::PageInfo { url, title } => {
                    if url.starts_with("https://example.com") && !title.trim().is_empty() {
                        page_loaded = true;
                        println!("Page loaded: {title} ({url})");
                    }
                }
                CdpEvent::Failed(reason) => bail!("CDP session failed: {reason}"),
                CdpEvent::Closed => bail!("CDP session closed unexpectedly"),
            }
        }

        if client.take_latest_frame().is_some() {
            rendered_frame = true;
        }

        if connected && page_loaded && rendered_frame {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    ensure!(connected, "CDP client did not connect");
    ensure!(
        page_loaded,
        "Obscura did not report the Example Domain page"
    );
    ensure!(rendered_frame, "Obscura did not produce a screencast frame");

    drop(client);
    engine.stop();

    let shutdown_deadline = Instant::now() + Duration::from_secs(15);
    let mut stopped = false;
    while Instant::now() < shutdown_deadline {
        if let Some(event) = engine.try_event() {
            match event {
                EngineEvent::Stopped => {
                    stopped = true;
                    break;
                }
                EngineEvent::Failed { reason } => bail!("Obscura shutdown failed: {reason}"),
                EngineEvent::Ready { .. } => {}
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
    ensure!(stopped, "Obscura did not stop within 15 seconds");

    println!("Obscura CDP smoke test passed.");
    Ok(())
}
