use serde::Deserialize;
use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

const STARTUP_TIMEOUT: Duration = Duration::from_secs(45);
const POLL_INTERVAL: Duration = Duration::from_millis(200);

#[derive(Debug)]
pub enum EngineEvent {
    Ready { websocket_url: String },
    Failed { reason: String },
    Stopped,
}

#[derive(Deserialize)]
struct ReadyFile {
    host: String,
    port: u16,
    websocket_path: String,
}

pub struct EngineSupervisor {
    stop_tx: Sender<()>,
    event_rx: Receiver<EngineEvent>,
}

impl EngineSupervisor {
    pub fn start(executable: PathBuf) -> Result<Self, String> {
        let (stop_tx, stop_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();

        thread::Builder::new()
            .name("obscura-engine".to_owned())
            .spawn(move || run_engine(executable, stop_rx, event_tx))
            .map_err(|error| format!("Не удалось создать поток движка Obscura: {error}"))?;

        Ok(Self { stop_tx, event_rx })
    }

    pub fn try_event(&self) -> Option<EngineEvent> {
        receive_engine_event(&self.event_rx)
    }

    pub fn stop(&self) {
        let _ = self.stop_tx.send(());
    }
}

impl Drop for EngineSupervisor {
    fn drop(&mut self) {
        let _ = self.stop_tx.send(());
    }
}

fn receive_engine_event(receiver: &Receiver<EngineEvent>) -> Option<EngineEvent> {
    match receiver.try_recv() {
        Ok(event) => Some(event),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(EngineEvent::Failed {
            reason: "Поток управления движком неожиданно завершился.".to_owned(),
        }),
    }
}

fn default_data_dir() -> Result<PathBuf, String> {
    let root =
        dirs::data_local_dir().ok_or_else(|| "Windows не сообщил путь Local AppData".to_owned())?;
    Ok(root.join("ObscuraBrowser"))
}

#[cfg(windows)]
pub(crate) fn secure_data_directory(path: &std::path::Path) -> Result<(), String> {
    let identity = Command::new("whoami")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .map_err(|error| format!("Не удалось определить SID текущей учётной записи: {error}"))?;
    if !identity.status.success() {
        return Err("Windows не смог определить SID текущей учётной записи.".to_owned());
    }
    let identity_line = String::from_utf8_lossy(&identity.stdout);
    let user_sid = identity_line
        .lines()
        .next()
        .and_then(|line| line.split(',').nth(1))
        .map(|value| value.trim().trim_matches('"'))
        .filter(|value| value.starts_with("S-1-"))
        .ok_or_else(|| "Windows вернул некорректный SID текущей учётной записи.".to_owned())?;

    let output = Command::new("icacls")
        .arg(path)
        .arg("/inheritance:r")
        .arg("/grant:r")
        .arg(format!("*{user_sid}:(OI)(CI)F"))
        .arg("/grant:r")
        .arg("*S-1-5-18:(OI)(CI)F")
        .arg("/T")
        .arg("/C")
        .output()
        .map_err(|error| format!("Не удалось запустить icacls для защиты профиля: {error}"))?;

    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "Не удалось ограничить доступ к данным браузера: {detail}"
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
pub(crate) fn secure_data_directory(_path: &std::path::Path) -> Result<(), String> {
    Ok(())
}

fn run_engine(executable: PathBuf, stop_rx: Receiver<()>, event_tx: Sender<EngineEvent>) {
    if !executable.is_file() {
        let _ = event_tx.send(EngineEvent::Failed {
            reason: format!(
                "Не найден Obscura: {}. Установите Obscura 0.2.9 или задайте OBSCURA_EXE.",
                executable.display()
            ),
        });
        return;
    }

    let result = launch_and_wait(&executable, &stop_rx, &event_tx);
    if let Err(reason) = result {
        let _ = event_tx.send(EngineEvent::Failed { reason });
    }
}

fn launch_and_wait(
    executable: &PathBuf,
    stop_rx: &Receiver<()>,
    event_tx: &Sender<EngineEvent>,
) -> Result<(), String> {
    let app_dir = default_data_dir()?;
    let profile_dir = app_dir.join("Profile");
    let runtime_dir = app_dir.join("Runtime");
    fs::create_dir_all(&profile_dir).map_err(|e| format!("Не удалось создать профиль: {e}"))?;
    fs::create_dir_all(&runtime_dir)
        .map_err(|e| format!("Не удалось создать runtime-папку: {e}"))?;
    secure_data_directory(&app_dir)?;

    let ready_path = runtime_dir.join("ready.json");
    let _ = fs::remove_file(&ready_path);

    let mut child = Command::new(executable)
        .arg("serve")
        .arg("--host")
        .arg("127.0.0.1")
        .arg("--port")
        .arg("0")
        .arg("--workers")
        .arg("1")
        .arg("--max-connections")
        .arg("4")
        .arg("--ready-file")
        .arg(&ready_path)
        .arg("--storage-dir")
        .arg(&profile_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Не удалось запустить Obscura: {e}"))?;

    let deadline = Instant::now() + STARTUP_TIMEOUT;
    let websocket_url = loop {
        if stop_requested(stop_rx) {
            terminate(&mut child);
            let _ = event_tx.send(EngineEvent::Stopped);
            return Ok(());
        }

        let ready = match read_ready_endpoint(&ready_path) {
            Ok(ready) => ready,
            Err(error) => {
                terminate(&mut child);
                return Err(error);
            }
        };
        if let Some(url) = ready {
            break url;
        }

        let process_status = match child.try_wait() {
            Ok(status) => status,
            Err(error) => {
                terminate(&mut child);
                return Err(format!("Не удалось проверить процесс Obscura: {error}"));
            }
        };
        if let Some(status) = process_status {
            return Err(format!("Obscura завершился до готовности (код: {status})."));
        }

        if Instant::now() >= deadline {
            terminate(&mut child);
            return Err("Obscura не опубликовал ready-файл за 45 секунд.".to_owned());
        }

        thread::sleep(POLL_INTERVAL);
    };

    let _ = event_tx.send(EngineEvent::Ready { websocket_url });

    loop {
        match stop_rx.recv_timeout(POLL_INTERVAL) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                terminate(&mut child);
                let _ = event_tx.send(EngineEvent::Stopped);
                return Ok(());
            }
            Err(RecvTimeoutError::Timeout) => {
                let process_status = match child.try_wait() {
                    Ok(status) => status,
                    Err(error) => {
                        terminate(&mut child);
                        return Err(format!("Не удалось проверить процесс Obscura: {error}"));
                    }
                };
                if let Some(status) = process_status {
                    return Err(format!("Процесс Obscura завершился: {status}."));
                }
            }
        }
    }
}

fn read_ready_endpoint(path: &PathBuf) -> Result<Option<String>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Не удалось прочитать ready-файл: {error}")),
    };

    let ready: ReadyFile = serde_json::from_slice(&bytes)
        .map_err(|e| format!("Некорректный ready-файл Obscura: {e}"))?;

    if ready.host != "127.0.0.1" || ready.port == 0 || ready.websocket_path != "/devtools/browser" {
        return Err("Obscura вернул неожиданный CDP endpoint; соединение отклонено.".to_owned());
    }

    Ok(Some(format!(
        "ws://{}:{}{}",
        ready.host, ready.port, ready.websocket_path
    )))
}

fn stop_requested(stop_rx: &Receiver<()>) -> bool {
    matches!(
        stop_rx.try_recv(),
        Ok(()) | Err(mpsc::TryRecvError::Disconnected)
    )
}

#[cfg(windows)]
fn terminate(child: &mut Child) {
    use std::os::windows::process::CommandExt;

    let pid = child.id().to_string();
    let result = Command::new("taskkill")
        .creation_flags(0x08000000)
        .args(["/PID", &pid, "/T", "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    if !matches!(result, Ok(status) if status.success()) {
        let _ = child.kill();
    }
    let _ = child.wait();
}

#[cfg(not(windows))]
fn terminate(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::read_ready_endpoint;
    use std::fs;

    fn temporary_ready_file(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "obscura-browser-ready-{}-{name}.json",
            std::process::id()
        ))
    }

    #[test]
    fn builds_only_loopback_browser_websocket_endpoint() {
        let path = temporary_ready_file("loopback");
        fs::write(
            &path,
            r#"{"pid":123,"host":"127.0.0.1","port":43127,"websocket_path":"/devtools/browser"}"#,
        )
        .unwrap();

        let endpoint = read_ready_endpoint(&path).unwrap();
        let _ = fs::remove_file(path);
        assert_eq!(
            endpoint.as_deref(),
            Some("ws://127.0.0.1:43127/devtools/browser")
        );
    }

    #[test]
    fn rejects_non_loopback_ready_file() {
        let path = temporary_ready_file("reject");
        fs::write(
            &path,
            r#"{"pid":123,"host":"0.0.0.0","port":43127,"websocket_path":"/devtools/browser"}"#,
        )
        .unwrap();

        let result = read_ready_endpoint(&path);
        let _ = fs::remove_file(path);
        assert!(result.is_err());
    }
}


#[cfg(test)]
mod event_channel_tests {
    use super::{receive_engine_event, EngineEvent};
    use std::sync::mpsc;

    #[test]
    fn reports_unexpected_supervisor_channel_disconnect() {
        let (sender, receiver) = mpsc::channel();
        drop(sender);

        match receive_engine_event(&receiver) {
            Some(EngineEvent::Failed { reason }) => {
                assert!(reason.contains("неожиданно завершился"));
            }
            _ => panic!("Ожидалось событие об аварийном завершении супервизора."),
        }
    }

    #[test]
    fn keeps_empty_event_channel_non_blocking() {
        let (_sender, receiver) = mpsc::channel();
        assert!(receive_engine_event(&receiver).is_none());
    }
}
