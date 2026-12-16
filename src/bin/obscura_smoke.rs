#![allow(dead_code)]

#[path = "../cdp.rs"]
mod cdp;
#[path = "../engine.rs"]
mod engine;

use anyhow::{anyhow, bail, ensure, Result};
use cdp::{CdpClient, CdpCommand, CdpEvent};
use engine::{EngineEvent, EngineSupervisor};
use std::thread;
use std::time::{Duration, Instant};

fn main() -> Result<()> {
    let engine = EngineSupervisor::start().map_err(|error| anyhow!(error))?;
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

    let client = CdpClient::connect(websocket_url);
    client.send(CdpCommand::Navigate("https://example.com".to_owned()));

    let navigation_deadline = Instant::now() + Duration::from_secs(60);
    let mut connected = false;
    let mut page_loaded = false;
    let mut rendered_frame = false;

    while Instant::now() < navigation_deadline {
        if let Some(event) = client.try_event() {
            match event {
                CdpEvent::Connected => connected = true,
                CdpEvent::PageInfo { url, title } => {
                    if url.starts_with("https://example.com") && !title.trim().is_empty() {
                        page_loaded = true;
                        println!("Page loaded: {title} ({url})");
                    }
                }
                CdpEvent::Frame(bytes) => {
                    if !bytes.is_empty() {
                        rendered_frame = true;
                    }
                }
                CdpEvent::Failed(reason) => bail!("CDP session failed: {reason}"),
                CdpEvent::Closed => bail!("CDP session closed unexpectedly"),
            }
        }

        if connected && page_loaded && rendered_frame {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    ensure!(connected, "CDP client did not connect");
    ensure!(page_loaded, "Obscura did not report the Example Domain page");
    ensure!(rendered_frame, "Obscura did not produce a screencast frame");

    drop(client);
    engine.stop();
    println!("Obscura CDP smoke test passed.");
    Ok(())
}
