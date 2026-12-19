#![allow(dead_code)]

#[path = "../cdp.rs"]
mod cdp;
#[path = "../downloads.rs"]
mod downloads;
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
    let engine = EngineSupervisor::start(executable).map_err(anyhow::Error::msg)?;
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

    const STRESS_TABS: usize = 4;
    let mut clients = Vec::with_capacity(STRESS_TABS);
    for index in 0..STRESS_TABS {
        let client = CdpClient::connect(websocket_url.clone()).map_err(anyhow::Error::msg)?;
        client.send(CdpCommand::SetScreencast(true));
        client.send(CdpCommand::Navigate(format!(
            "https://example.com/?obscura_stress_tab={index}"
        )));
        clients.push(client);
    }

    let navigation_deadline = Instant::now() + Duration::from_secs(90);
    let mut connected = [false; STRESS_TABS];
    let mut page_loaded = [false; STRESS_TABS];
    let mut rendered_frame = [false; STRESS_TABS];

    while Instant::now() < navigation_deadline {
        for (index, client) in clients.iter().enumerate() {
            while let Some(event) = client.try_event() {
                match event {
                    CdpEvent::Connected => connected[index] = true,
                    CdpEvent::PageInfo { url, title } => {
                        if url.contains(&format!("obscura_stress_tab={index}"))
                            && !title.trim().is_empty()
                        {
                            page_loaded[index] = true;
                            println!("Tab {} loaded: {title} ({url})", index + 1);
                        }
                    }
                    CdpEvent::DownloadCompleted { .. } | CdpEvent::DownloadFailed { .. } => {}
                    CdpEvent::Failed(reason) => bail!("CDP session {} failed: {reason}", index + 1),
                    CdpEvent::Closed => bail!("CDP session {} closed unexpectedly", index + 1),
                }
            }
            if client.take_latest_frame().is_some() {
                rendered_frame[index] = true;
            }
        }

        if connected.iter().all(|value| *value)
            && page_loaded.iter().all(|value| *value)
            && rendered_frame.iter().all(|value| *value)
        {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    for index in 0..STRESS_TABS {
        ensure!(connected[index], "CDP client {} did not connect", index + 1);
        ensure!(page_loaded[index], "Tab {} did not load its URL", index + 1);
        ensure!(
            rendered_frame[index],
            "Tab {} did not render a frame",
            index + 1
        );
    }

    drop(clients);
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

    println!("Obscura four-tab CDP stress smoke test passed.");
    Ok(())
}
