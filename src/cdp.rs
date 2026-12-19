use crate::downloads::{filename_from_content_disposition, save_download, MAX_DOWNLOAD_BYTES};
use base64::Engine as _;
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{connect, Message, WebSocket};

const FRAME_WIDTH: u32 = 1280;
const FRAME_HEIGHT: u32 = 720;
// Bound attachment bookkeeping so a page cannot accumulate unlimited pending requests.
const MAX_PENDING_DOWNLOADS: usize = 4;

#[derive(Debug)]
pub enum CdpEvent {
    Connected,
    PageInfo {
        url: String,
        title: String,
    },
    DownloadCompleted {
        filename: String,
        path: String,
        size: u64,
    },
    DownloadFailed {
        filename: String,
        reason: String,
    },
    Failed(String),
    Closed,
}

#[derive(Debug)]
pub enum CdpCommand {
    Navigate(String),
    Back,
    Forward,
    Reload,
    SetScreencast(bool),
    MouseMoved {
        x: f64,
        y: f64,
    },
    MouseButton {
        x: f64,
        y: f64,
        button: String,
        pressed: bool,
    },
    Wheel {
        x: f64,
        y: f64,
        delta_x: f64,
        delta_y: f64,
    },
    InsertText(String),
    Key {
        key: String,
        code: String,
        windows_virtual_key_code: u32,
        pressed: bool,
    },
    Close,
}

struct PendingDownload {
    filename: String,
}

pub struct CdpClient {
    command_tx: Sender<CdpCommand>,
    event_rx: Receiver<CdpEvent>,
    latest_frame: Arc<Mutex<Option<Vec<u8>>>>,
}

impl CdpClient {
    pub fn connect(endpoint: String) -> Result<Self, String> {
        let (command_tx, command_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let latest_frame = Arc::new(Mutex::new(None));
        let worker_frame = Arc::clone(&latest_frame);

        thread::Builder::new()
            .name("obscura-cdp".to_owned())
            .spawn(move || run_cdp(endpoint, command_rx, event_tx, worker_frame))
            .map_err(|error| format!("Не удалось создать поток CDP: {error}"))?;

        Ok(Self {
            command_tx,
            event_rx,
            latest_frame,
        })
    }

    pub fn send(&self, command: CdpCommand) {
        let _ = self.command_tx.send(command);
    }

    pub fn try_event(&self) -> Option<CdpEvent> {
        receive_cdp_event(&self.event_rx)
    }

    pub fn take_latest_frame(&self) -> Option<Vec<u8>> {
        self.latest_frame.lock().ok()?.take()
    }

    pub fn clear_latest_frame(&self) {
        if let Ok(mut frame) = self.latest_frame.lock() {
            *frame = None;
        }
    }
}

impl Drop for CdpClient {
    fn drop(&mut self) {
        let _ = self.command_tx.send(CdpCommand::Close);
    }
}

fn receive_cdp_event(receiver: &Receiver<CdpEvent>) -> Option<CdpEvent> {
    match receiver.try_recv() {
        Ok(event) => Some(event),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(CdpEvent::Failed(
            "CDP-поток вкладки неожиданно завершился.".to_owned(),
        )),
    }
}

fn run_cdp(
    endpoint: String,
    command_rx: Receiver<CdpCommand>,
    event_tx: Sender<CdpEvent>,
    latest_frame: Arc<Mutex<Option<Vec<u8>>>>,
) {
    if let Err(error) = run_session(&endpoint, command_rx, &event_tx, &latest_frame) {
        let _ = event_tx.send(CdpEvent::Failed(error));
    }
}

fn run_session(
    endpoint: &str,
    command_rx: Receiver<CdpCommand>,
    event_tx: &Sender<CdpEvent>,
    latest_frame: &Arc<Mutex<Option<Vec<u8>>>>,
) -> Result<(), String> {
    let (mut socket, _) =
        connect(endpoint).map_err(|error| format!("Не удалось подключиться к CDP: {error}"))?;

    match socket.get_mut() {
        MaybeTlsStream::Plain(stream) => stream
            .set_nonblocking(true)
            .map_err(|error| format!("Не удалось включить non-blocking CDP: {error}"))?,
        _ => return Err("Для локального CDP ожидалось обычное WebSocket-соединение.".to_owned()),
    }

    let mut next_id = 1_u64;
    send_command(
        &mut socket,
        next_id,
        "Target.createTarget",
        json!({ "url": "about:blank" }),
        None,
    )?;
    let created = wait_for_response(&mut socket, next_id, Duration::from_secs(10))?;
    next_id += 1;
    let target_id = created["result"]["targetId"]
        .as_str()
        .ok_or_else(|| "CDP не вернул targetId для новой вкладки.".to_owned())?
        .to_owned();

    send_command(
        &mut socket,
        next_id,
        "Target.attachToTarget",
        json!({ "targetId": target_id, "flatten": true }),
        None,
    )?;
    let attached = wait_for_response(&mut socket, next_id, Duration::from_secs(10))?;
    next_id += 1;
    let session_id = attached["result"]["sessionId"]
        .as_str()
        .ok_or_else(|| "CDP не вернул sessionId для вкладки.".to_owned())?
        .to_owned();

    send_and_wait(
        &mut socket,
        next_id,
        "Page.enable",
        json!({}),
        Some(&session_id),
    )?;
    next_id += 1;
    send_and_wait(
        &mut socket,
        next_id,
        "Network.enable",
        json!({}),
        Some(&session_id),
    )?;
    next_id += 1;
    send_and_wait(
        &mut socket,
        next_id,
        "Runtime.enable",
        json!({}),
        Some(&session_id),
    )?;
    next_id += 1;
    send_and_wait(
        &mut socket,
        next_id,
        "Emulation.setDeviceMetricsOverride",
        json!({
            "width": FRAME_WIDTH,
            "height": FRAME_HEIGHT,
            "deviceScaleFactor": 1,
            "mobile": false
        }),
        Some(&session_id),
    )?;
    next_id += 1;
    let _ = event_tx.send(CdpEvent::Connected);
    let mut pending_page_info = None;
    let mut page_info_refresh_pending = false;
    let mut pending_downloads: std::collections::HashMap<String, PendingDownload> =
        std::collections::HashMap::new();
    let mut pending_download_responses: std::collections::HashMap<u64, PendingDownload> =
        std::collections::HashMap::new();

    loop {
        loop {
            match command_rx.try_recv() {
                Ok(CdpCommand::Navigate(url)) => {
                    send_command(
                        &mut socket,
                        next_id,
                        "Page.navigate",
                        json!({ "url": url }),
                        Some(&session_id),
                    )?;
                    next_id += 1;
                }
                Ok(CdpCommand::Back) => {
                    send_command(
                        &mut socket,
                        next_id,
                        "Runtime.evaluate",
                        json!({ "expression": "history.back()" }),
                        Some(&session_id),
                    )?;
                    next_id += 1;
                }
                Ok(CdpCommand::Forward) => {
                    send_command(
                        &mut socket,
                        next_id,
                        "Runtime.evaluate",
                        json!({ "expression": "history.forward()" }),
                        Some(&session_id),
                    )?;
                    next_id += 1;
                }
                Ok(CdpCommand::Reload) => {
                    send_command(
                        &mut socket,
                        next_id,
                        "Page.reload",
                        json!({ "ignoreCache": false }),
                        Some(&session_id),
                    )?;
                    next_id += 1;
                }
                Ok(CdpCommand::SetScreencast(enabled)) => {
                    let method = if enabled {
                        "Page.startScreencast"
                    } else {
                        "Page.stopScreencast"
                    };
                    let params = if enabled {
                        json!({
                            "format": "jpeg",
                            "quality": 60,
                            "maxWidth": FRAME_WIDTH,
                            "maxHeight": FRAME_HEIGHT,
                            "everyNthFrame": 3
                        })
                    } else {
                        json!({})
                    };
                    send_command(&mut socket, next_id, method, params, Some(&session_id))?;
                    next_id += 1;
                }
                Ok(CdpCommand::MouseMoved { x, y }) => {
                    send_command(
                        &mut socket,
                        next_id,
                        "Input.dispatchMouseEvent",
                        json!({ "type": "mouseMoved", "x": x, "y": y }),
                        Some(&session_id),
                    )?;
                    next_id += 1;
                }
                Ok(CdpCommand::MouseButton {
                    x,
                    y,
                    button,
                    pressed,
                }) => {
                    send_command(
                        &mut socket,
                        next_id,
                        "Input.dispatchMouseEvent",
                        json!({
                            "type": if pressed { "mousePressed" } else { "mouseReleased" },
                            "x": x,
                            "y": y,
                            "button": button,
                            "clickCount": 1
                        }),
                        Some(&session_id),
                    )?;
                    next_id += 1;
                }
                Ok(CdpCommand::Wheel {
                    x,
                    y,
                    delta_x,
                    delta_y,
                }) => {
                    send_command(
                        &mut socket,
                        next_id,
                        "Input.dispatchMouseEvent",
                        json!({
                            "type": "mouseWheel",
                            "x": x,
                            "y": y,
                            "deltaX": delta_x,
                            "deltaY": delta_y
                        }),
                        Some(&session_id),
                    )?;
                    next_id += 1;
                }
                Ok(CdpCommand::InsertText(text)) => {
                    send_command(
                        &mut socket,
                        next_id,
                        "Input.insertText",
                        json!({ "text": text }),
                        Some(&session_id),
                    )?;
                    next_id += 1;
                }
                Ok(CdpCommand::Key {
                    key,
                    code,
                    windows_virtual_key_code,
                    pressed,
                }) => {
                    send_command(
                        &mut socket,
                        next_id,
                        "Input.dispatchKeyEvent",
                        json!({
                            "type": if pressed { "keyDown" } else { "keyUp" },
                            "key": key,
                            "code": code,
                            "windowsVirtualKeyCode": windows_virtual_key_code
                        }),
                        Some(&session_id),
                    )?;
                    next_id += 1;
                }
                Ok(CdpCommand::Close) => {
                    let _ = send_command(
                        &mut socket,
                        next_id,
                        "Target.closeTarget",
                        json!({ "targetId": target_id }),
                        None,
                    );
                    let _ = event_tx.send(CdpEvent::Closed);
                    return Ok(());
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }

        match socket.read() {
            Ok(Message::Text(text)) => {
                let message: Value = serde_json::from_str(&text)
                    .map_err(|error| format!("Некорректное CDP-сообщение: {error}"))?;

                if let Some(response_id) = message["id"].as_u64() {
                    if let Some(download) = pending_download_responses.remove(&response_id) {
                        finish_download_response(&message, download, event_tx);
                        continue;
                    }
                }

                if message["method"] == "Network.responseReceived" {
                    let response = &message["params"]["response"];
                    let headers = response["headers"].as_object();
                    let content_disposition = headers.and_then(|headers| {
                        headers
                            .iter()
                            .find(|(name, _)| name.eq_ignore_ascii_case("content-disposition"))
                            .and_then(|(_, value)| value.as_str())
                    });
                    if let Some(disposition) = content_disposition
                        .filter(|value| value.to_ascii_lowercase().contains("attachment"))
                    {
                        let request_id = message["params"]["requestId"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned();
                        if !request_id.is_empty() {
                            let content_length = headers.and_then(|headers| {
                                headers
                                    .iter()
                                    .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                                    .and_then(|(_, value)| value.as_str())
                                    .and_then(|value| value.parse::<u64>().ok())
                            });
                            let response_url = response["url"].as_str().unwrap_or_default();
                            let filename = filename_from_content_disposition(disposition)
                                .unwrap_or_else(|| fallback_download_filename(response_url));
                            if content_length.is_some_and(|size| size > MAX_DOWNLOAD_BYTES) {
                                let _ = event_tx.send(CdpEvent::DownloadFailed {
                                    filename,
                                    reason: format!(
                                        "Файл превышает лимит {} МБ.",
                                        MAX_DOWNLOAD_BYTES / (1024 * 1024)
                                    ),
                                });
                            } else if pending_downloads.len() + pending_download_responses.len()
                                >= MAX_PENDING_DOWNLOADS
                            {
                                let _ = event_tx.send(CdpEvent::DownloadFailed {
                                    filename,
                                    reason: "Слишком много одновременных загрузок. Дождитесь завершения текущих.".to_owned(),
                                });
                            } else {
                                pending_downloads.insert(request_id, PendingDownload { filename });
                            }
                        }
                    }
                } else if message["method"] == "Network.loadingFinished" {
                    let request_id = message["params"]["requestId"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned();
                    if let Some(download) = pending_downloads.remove(&request_id) {
                        // CDP reports the transferred response size before getResponseBody.
                        // Reject oversized attachments before asking CDP to materialize a
                        // second, base64-encoded copy of the response in this process.
                        let encoded_size = message["params"]["encodedDataLength"].as_u64();
                        if encoded_download_size_exceeds_limit(encoded_size) {
                            let _ = event_tx.send(CdpEvent::DownloadFailed {
                                filename: download.filename,
                                reason: format!(
                                    "Файл превышает лимит загрузки {} МБ.",
                                    MAX_DOWNLOAD_BYTES / (1024 * 1024)
                                ),
                            });
                        } else {
                            let response_id = next_id;
                            match send_command(
                                &mut socket,
                                response_id,
                                "Network.getResponseBody",
                                json!({ "requestId": request_id }),
                                Some(&session_id),
                            ) {
                                Ok(()) => {
                                    pending_download_responses.insert(response_id, download);
                                    next_id += 1;
                                }
                                Err(reason) => {
                                    let _ = event_tx.send(CdpEvent::DownloadFailed {
                                        filename: download.filename,
                                        reason,
                                    });
                                }
                            }
                        }
                    }
                } else if message["method"] == "Network.loadingFailed" {
                    let request_id = message["params"]["requestId"].as_str().unwrap_or_default();
                    if let Some(download) = pending_downloads.remove(request_id) {
                        let reason = message["params"]["errorText"]
                            .as_str()
                            .unwrap_or("Сетевая загрузка прервана.")
                            .to_owned();
                        let _ = event_tx.send(CdpEvent::DownloadFailed {
                            filename: download.filename,
                            reason,
                        });
                    }
                }

                let is_navigation_event = message["method"] == "Page.loadEventFired"
                    || message["method"] == "Page.navigatedWithinDocument";
                if is_navigation_event {
                    if pending_page_info.is_some() {
                        page_info_refresh_pending = true;
                    } else {
                        let metadata_id = next_id;
                        if send_command(
                            &mut socket,
                            metadata_id,
                            "Runtime.evaluate",
                            json!({
                                "expression": "({ url: window.location.href, title: document.title })",
                                "returnByValue": true
                            }),
                            Some(&session_id),
                        )
                        .is_ok()
                        {
                            pending_page_info = Some(metadata_id);
                            next_id += 1;
                        }
                    }
                } else if pending_page_info.is_some() && message["id"].as_u64() == pending_page_info
                {
                    let value = &message["result"]["result"]["value"];
                    if let (Some(url), Some(title)) =
                        (value["url"].as_str(), value["title"].as_str())
                    {
                        let _ = event_tx.send(CdpEvent::PageInfo {
                            url: url.to_owned(),
                            title: title.to_owned(),
                        });
                    }
                    pending_page_info = None;
                    if page_info_refresh_pending {
                        page_info_refresh_pending = false;
                        let metadata_id = next_id;
                        if send_command(
                            &mut socket,
                            metadata_id,
                            "Runtime.evaluate",
                            json!({
                                "expression": "({ url: window.location.href, title: document.title })",
                                "returnByValue": true
                            }),
                            Some(&session_id),
                        )
                        .is_ok()
                        {
                            pending_page_info = Some(metadata_id);
                            next_id += 1;
                        }
                    }
                } else if message["method"] == "Page.screencastFrame" {
                    if let (Some(data), Some(frame_id)) = (
                        message["params"]["data"].as_str(),
                        message["params"]["sessionId"].as_u64(),
                    ) {
                        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) {
                            if let Ok(mut frame) = latest_frame.lock() {
                                *frame = Some(bytes);
                            }
                        }
                        let _ = send_command(
                            &mut socket,
                            next_id,
                            "Page.screencastFrameAck",
                            json!({ "sessionId": frame_id }),
                            Some(&session_id),
                        );
                        next_id += 1;
                    }
                }
            }
            Ok(Message::Ping(payload)) => {
                let _ = socket.send(Message::Pong(payload));
            }
            Ok(Message::Close(_)) => {
                let _ = event_tx.send(CdpEvent::Closed);
                return Ok(());
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(error))
                if error.kind() == ErrorKind::WouldBlock
                    || error.kind() == ErrorKind::Interrupted =>
            {
                thread::sleep(Duration::from_millis(20));
            }
            Err(tungstenite::Error::ConnectionClosed) | Err(tungstenite::Error::AlreadyClosed) => {
                let _ = event_tx.send(CdpEvent::Closed);
                return Ok(());
            }
            Err(error) => return Err(format!("Ошибка CDP WebSocket: {error}")),
        }
    }
}

fn encoded_download_size_exceeds_limit(encoded_size: Option<u64>) -> bool {
    encoded_size.is_some_and(|size| size > MAX_DOWNLOAD_BYTES)
}

fn fallback_download_filename(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|parsed| {
            parsed
                .path_segments()
                .and_then(|mut segments| segments.next_back().map(ToOwned::to_owned))
        })
        .filter(|filename| !filename.is_empty())
        .unwrap_or_else(|| "download.bin".to_owned())
}

fn finish_download_response(
    message: &Value,
    download: PendingDownload,
    event_tx: &Sender<CdpEvent>,
) {
    if let Some(error) = message.get("error") {
        let _ = event_tx.send(CdpEvent::DownloadFailed {
            filename: download.filename,
            reason: format!("Obscura не вернул тело файла: {error}"),
        });
        return;
    }
    let Some(body) = message["result"]["body"].as_str() else {
        let _ = event_tx.send(CdpEvent::DownloadFailed {
            filename: download.filename,
            reason: "Obscura не вернул содержимое файла.".to_owned(),
        });
        return;
    };
    let bytes = if message["result"]["base64Encoded"].as_bool() == Some(true) {
        match base64::engine::general_purpose::STANDARD.decode(body) {
            Ok(bytes) => bytes,
            Err(error) => {
                let _ = event_tx.send(CdpEvent::DownloadFailed {
                    filename: download.filename,
                    reason: format!("Не удалось декодировать файл: {error}"),
                });
                return;
            }
        }
    } else {
        body.as_bytes().to_vec()
    };
    if bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
        let _ = event_tx.send(CdpEvent::DownloadFailed {
            filename: download.filename,
            reason: format!(
                "Файл превышает лимит загрузки {} МБ.",
                MAX_DOWNLOAD_BYTES / (1024 * 1024)
            ),
        });
        return;
    }
    match save_download(&download.filename, &bytes) {
        Ok(saved) => {
            let _ = event_tx.send(CdpEvent::DownloadCompleted {
                filename: saved.filename,
                path: saved.path,
                size: saved.size,
            });
        }
        Err(reason) => {
            let _ = event_tx.send(CdpEvent::DownloadFailed {
                filename: download.filename,
                reason,
            });
        }
    }
}

fn send_command(
    socket: &mut WebSocket<MaybeTlsStream<std::net::TcpStream>>,
    id: u64,
    method: &str,
    params: Value,
    session_id: Option<&str>,
) -> Result<(), String> {
    let mut command = json!({
        "id": id,
        "method": method,
        "params": params
    });
    if let Some(session_id) = session_id {
        command["sessionId"] = Value::String(session_id.to_owned());
    }
    socket
        .send(Message::Text(command.to_string()))
        .map_err(|error| format!("Не удалось отправить CDP-команду {method}: {error}"))
}

fn send_and_wait(
    socket: &mut WebSocket<MaybeTlsStream<std::net::TcpStream>>,
    id: u64,
    method: &str,
    params: Value,
    session_id: Option<&str>,
) -> Result<Value, String> {
    send_command(socket, id, method, params, session_id)?;
    wait_for_response(socket, id, Duration::from_secs(10))
}

fn wait_for_response(
    socket: &mut WebSocket<MaybeTlsStream<std::net::TcpStream>>,
    expected_id: u64,
    timeout: Duration,
) -> Result<Value, String> {
    let deadline = Instant::now() + timeout;
    loop {
        if Instant::now() >= deadline {
            return Err(format!(
                "Тайм-аут ожидания ответа CDP на запрос {expected_id}."
            ));
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                let message: Value = serde_json::from_str(&text)
                    .map_err(|error| format!("Некорректный ответ CDP: {error}"))?;
                if message["id"].as_u64() == Some(expected_id) {
                    if let Some(error) = message.get("error") {
                        return Err(format!("CDP отклонил запрос: {error}"));
                    }
                    return Ok(message);
                }
            }
            Ok(Message::Ping(payload)) => {
                let _ = socket.send(Message::Pong(payload));
            }
            Ok(Message::Close(_)) => {
                return Err("CDP закрыл соединение при инициализации.".to_owned())
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(error))
                if error.kind() == ErrorKind::WouldBlock
                    || error.kind() == ErrorKind::Interrupted =>
            {
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => return Err(format!("Ошибка при инициализации CDP: {error}")),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::encoded_download_size_exceeds_limit;
    use crate::downloads::MAX_DOWNLOAD_BYTES;

    #[test]
    fn rejects_downloads_over_limit_before_fetching_response_body() {
        assert!(!encoded_download_size_exceeds_limit(None));
        assert!(!encoded_download_size_exceeds_limit(Some(
            MAX_DOWNLOAD_BYTES
        )));
        assert!(encoded_download_size_exceeds_limit(Some(
            MAX_DOWNLOAD_BYTES + 1
        )));
    }
}

#[cfg(test)]
mod event_channel_tests {
    use super::{receive_cdp_event, CdpEvent};
    use std::sync::mpsc;

    #[test]
    fn reports_unexpected_cdp_worker_exit() {
        let (sender, receiver) = mpsc::channel();
        drop(sender);

        match receive_cdp_event(&receiver) {
            Some(CdpEvent::Failed(reason)) => {
                assert!(reason.contains("CDP-поток"));
            }
            _ => panic!("Ожидалось событие об аварийном завершении CDP."),
        }
    }

    #[test]
    fn keeps_empty_cdp_event_channel_non_blocking() {
        let (_sender, receiver) = mpsc::channel();
        assert!(receive_cdp_event(&receiver).is_none());
    }
}
