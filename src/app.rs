use crate::cdp::{CdpClient, CdpCommand, CdpEvent};
use crate::downloads::{download_directory, DownloadRecord};
use crate::engine::{EngineEvent, EngineSupervisor};
use crate::navigation::normalize_address;
use crate::storage::{BackupInfo, BackupVerification, Storage};
use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;

const MAX_TABS: usize = 4;

#[derive(Clone)]
struct BrowserTab {
    title: String,
    address: String,
}

impl BrowserTab {
    fn new() -> Self {
        Self {
            title: "Новая вкладка".to_owned(),
            address: String::new(),
        }
    }
}

pub struct ObscuraApp {
    tabs: Vec<BrowserTab>,
    active_tab: usize,
    address_input: String,
    bookmarks: Vec<String>,
    history: Vec<String>,
    downloads: Vec<DownloadRecord>,
    status: String,
    engine: Option<EngineSupervisor>,
    engine_endpoint: Option<String>,
    engine_status: String,
    cdp: HashMap<usize, CdpClient>,
    screencast_tab: Option<usize>,
    page_textures: HashMap<usize, egui::TextureHandle>,
    storage: Option<Storage>,
    address_focus: bool,
    home_url: String,
    search_provider: String,
    settings_open: bool,
    sidebar_open: bool,
    restore_confirmation: Option<PathBuf>,
    storage_error: Option<String>,
    recovery_backups: Vec<BackupInfo>,
    recovery_window_open: bool,
}

impl ObscuraApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals = egui::Visuals::dark();
        // Obscura / Deep Graphite — warm charcoal surfaces with a restrained teal accent.
        let base = egui::Color32::from_rgb(23, 26, 32); // #171A20
        let panel = egui::Color32::from_rgb(39, 34, 45); // #20252D
        let elevated = egui::Color32::from_rgb(39, 46, 56); // #272E38
        let border = egui::Color32::from_rgb(52, 61, 73); // #343D49
        let primary = egui::Color32::from_rgb(241, 244, 248); // #F1F4F8
        let secondary = egui::Color32::from_rgb(161, 172, 186); // #A1ACBA
        let accent = egui::Color32::from_rgb(104, 211, 185); // brighter mint
        let warm = egui::Color32::from_rgb(221, 171, 111); // warm secondary accent
        style.visuals.dark_mode = true;
        style.visuals.window_fill = egui::Color32::from_rgb(29, 34, 42);
        style.visuals.window_stroke = egui::Stroke::new(1.2_f32, border);
        style.visuals.panel_fill = base;
        style.visuals.extreme_bg_color = base;
        style.visuals.faint_bg_color = elevated;
        style.visuals.override_text_color = Some(primary);
        style.visuals.selection.bg_fill = egui::Color32::from_rgb(32, 58, 55);
        style.visuals.selection.stroke = egui::Stroke::new(1.0_f32, accent);
        style.visuals.window_stroke = egui::Stroke::new(1.0_f32, border);
        style.visuals.widgets.noninteractive.bg_fill = panel;
        style.visuals.widgets.noninteractive.rounding = egui::Rounding::same(9.0);
        style.visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, secondary);
        style.visuals.widgets.inactive.bg_fill = elevated;
        style.visuals.widgets.inactive.weak_bg_fill = egui::Color32::from_rgb(34, 41, 49);
        style.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, border);
        style.visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, primary);
        style.visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(57, 91, 84);
        style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.2_f32, accent);
        style.visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, base);
        style.visuals.widgets.active.bg_fill = egui::Color32::from_rgb(47, 117, 101);
        style.visuals.widgets.active.bg_stroke = egui::Stroke::new(1.2_f32, accent);
        style.visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, base);
        style.visuals.widgets.inactive.rounding = egui::Rounding::same(10.0);
        style.visuals.widgets.hovered.rounding = egui::Rounding::same(10.0);
        style.visuals.widgets.active.rounding = egui::Rounding::same(10.0);
        style.visuals.window_rounding = egui::Rounding::same(14.0);
        style.visuals.hyperlink_color = warm;
        style.visuals.warn_fg_color = warm;
        style.spacing.item_spacing = egui::vec2(11.0, 11.0);
        style.spacing.button_padding = egui::vec2(13.0, 10.0);
        style.spacing.interact_size = egui::vec2(42.0, 42.0);
        style.spacing.text_edit_width = 460.0;
        style.spacing.window_margin = egui::Margin::same(18.0);
        cc.egui_ctx.set_style(style);

        let mut storage_error = None;
        let storage = match Storage::open() {
            Ok(storage) => Some(storage),
            Err(error) => {
                tracing::error!("Browser storage unavailable: {error:#}");
                storage_error = Some(format!("{error:#}"));
                None
            }
        };
        let recovery_backups = if storage.is_none() {
            Storage::recovery_backups().unwrap_or_default()
        } else {
            Vec::new()
        };
        let bookmarks = storage
            .as_ref()
            .and_then(|storage| storage.load_bookmarks().ok())
            .unwrap_or_default();
        let history = storage
            .as_ref()
            .and_then(|storage| storage.load_history().ok())
            .unwrap_or_default();
        let downloads = storage
            .as_ref()
            .and_then(|storage| storage.load_downloads().ok())
            .unwrap_or_default();
        let search_provider = storage
            .as_ref()
            .and_then(|storage| storage.setting("search_provider").ok().flatten())
            .unwrap_or_else(|| "google".to_owned());
        let home_url = storage
            .as_ref()
            .and_then(|storage| storage.setting("home_url").ok().flatten())
            .and_then(|value| normalize_address(&value, &search_provider))
            .unwrap_or_else(|| "about:blank".to_owned());
        let (saved_tabs, saved_active_tab) = storage
            .as_ref()
            .and_then(|storage| storage.load_session().ok())
            .unwrap_or_default();
        let mut tabs = saved_tabs
            .into_iter()
            .take(MAX_TABS)
            .filter_map(|(title, address)| {
                let address = normalize_address(&address, &search_provider)?;
                Some(BrowserTab {
                    title: if title.trim().is_empty() {
                        address.clone()
                    } else {
                        title
                    },
                    address,
                })
            })
            .collect::<Vec<_>>();
        if tabs.is_empty() {
            let mut initial_tab = BrowserTab::new();
            initial_tab.address = home_url.clone();
            tabs.push(initial_tab);
        }
        let active_tab = saved_active_tab.min(tabs.len().saturating_sub(1));
        let address_input = tabs[active_tab].address.clone();
        let status = if storage.is_some() {
            "Интерфейс запущен. Подключите установленный движок Obscura.".to_owned()
        } else {
            "Локальное хранилище недоступно; закладки и история не будут сохранены.".to_owned()
        };

        let recovery_window_open = storage.is_none();
        Self {
            tabs,
            active_tab,
            address_input,
            bookmarks,
            history,
            downloads,
            status,
            engine: None,
            engine_endpoint: None,
            engine_status: "Не подключён".to_owned(),
            cdp: HashMap::new(),
            screencast_tab: None,
            page_textures: HashMap::new(),
            storage,
            address_focus: false,
            home_url,
            search_provider,
            settings_open: false,
            sidebar_open: false,
            restore_confirmation: None,
            storage_error,
            recovery_backups,
            recovery_window_open,
        }
    }

    fn navigate(&mut self) {
        let Some(address) = normalize_address(&self.address_input, &self.search_provider) else {
            return;
        };

        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.address = address.clone();
            tab.title = address.clone();
        }
        self.address_input = address.clone();
        self.persist_session();
        if let Some(cdp) = self.cdp.get(&self.active_tab) {
            cdp.send(CdpCommand::Navigate(address));
            self.status = "Переход отправлен движку Obscura.".to_owned();
        } else {
            self.status = "Адрес сохранён. Сначала подключите движок Obscura.".to_owned();
        }
    }

    fn new_tab(&mut self) {
        if self.tabs.len() >= MAX_TABS {
            self.status = format!("Доступно не более {MAX_TABS} вкладок в текущей версии.");
            return;
        }
        let tab_id = self.tabs.len();
        let mut tab = BrowserTab::new();
        tab.address = self.home_url.clone();
        self.tabs.push(tab);
        self.active_tab = tab_id;
        self.address_input = self.home_url.clone();
        if let Some(endpoint) = self.engine_endpoint.clone() {
            match CdpClient::connect(endpoint) {
                Ok(client) => {
                    client.send(CdpCommand::Navigate(self.home_url.clone()));
                    self.cdp.insert(tab_id, client);
                }
                Err(error) => {
                    self.status = format!("Не удалось открыть вкладку: {error}");
                }
            }
        }
        self.persist_session();
    }

    fn close_tab(&mut self, tab_id: usize) {
        if tab_id >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 {
            self.tabs[0] = BrowserTab::new();
            self.tabs[0].address = self.home_url.clone();
            self.address_input = self.home_url.clone();
            self.cdp.remove(&0);
            self.page_textures.remove(&0);
            // The replacement tab gets a new CDP client, so it must start a new screencast.
            self.screencast_tab = None;
            if let Some(endpoint) = self.engine_endpoint.clone() {
                match CdpClient::connect(endpoint) {
                    Ok(client) => {
                        client.send(CdpCommand::Navigate(self.home_url.clone()));
                        self.cdp.insert(0, client);
                    }
                    Err(error) => {
                        self.status = format!("Не удалось восстановить вкладку: {error}");
                    }
                }
            }
            self.active_tab = 0;
            self.persist_session();
            return;
        }

        self.tabs.remove(tab_id);
        let old_clients = std::mem::take(&mut self.cdp);
        for (old_id, client) in old_clients {
            if old_id < tab_id {
                self.cdp.insert(old_id, client);
            } else if old_id > tab_id {
                self.cdp.insert(old_id - 1, client);
            }
        }

        let old_textures = std::mem::take(&mut self.page_textures);
        for (old_id, texture) in old_textures {
            if old_id < tab_id {
                self.page_textures.insert(old_id, texture);
            } else if old_id > tab_id {
                self.page_textures.insert(old_id - 1, texture);
            }
        }

        self.screencast_tab = None;
        if self.active_tab == tab_id {
            self.active_tab = tab_id.min(self.tabs.len() - 1);
        } else if self.active_tab > tab_id {
            self.active_tab -= 1;
        }
        self.sync_address_from_tab();
        self.persist_session();
    }

    fn start_engine(&mut self) {
        if self.engine.is_some() {
            return;
        }
        let executable = std::env::var_os("OBSCURA_EXE")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|exe| exe.parent().map(|dir| dir.join("obscura.exe")))
                    .filter(|path| path.is_file())
            })
            .or_else(|| {
                dirs::home_dir().map(|home| {
                    home.join("AppData")
                        .join("Local")
                        .join("Programs")
                        .join("Obscura")
                        .join("obscura.exe")
                })
            })
            .unwrap_or_else(|| PathBuf::from("obscura.exe"));

        self.engine_status = "Запуск…".to_owned();
        self.status = format!("Запускается {}", executable.display());
        match EngineSupervisor::start(executable) {
            Ok(engine) => self.engine = Some(engine),
            Err(error) => {
                self.engine_status = "Ошибка запуска".to_owned();
                self.status = error;
            }
        }
    }

    fn toggle_current_bookmark(&mut self) {
        let Some(address) = self
            .tabs
            .get(self.active_tab)
            .map(|tab| tab.address.clone())
            .filter(|address| !address.is_empty())
        else {
            self.status = "Сначала откройте страницу, которую хотите сохранить.".to_owned();
            return;
        };

        if self.bookmarks.iter().any(|bookmark| bookmark == &address) {
            let Some(storage) = &self.storage else {
                self.status = "Хранилище недоступно.".to_owned();
                return;
            };
            match storage.remove_bookmark(&address) {
                Ok(()) => {
                    self.bookmarks.retain(|bookmark| bookmark != &address);
                    self.status = "Закладка удалена.".to_owned();
                }
                Err(error) => {
                    self.status = format!("Не удалось удалить закладку: {error}");
                }
            }
        } else {
            let Some(storage) = &self.storage else {
                self.status = "Хранилище недоступно.".to_owned();
                return;
            };
            match storage.add_bookmark(&address) {
                Ok(()) => {
                    self.bookmarks.push(address);
                    self.status = "Страница добавлена в закладки.".to_owned();
                }
                Err(error) => {
                    self.status = format!("Не удалось сохранить закладку: {error}");
                }
            }
        }
    }

    fn reconnect_missing_tabs(&mut self) {
        let Some(endpoint) = self.engine_endpoint.clone() else {
            self.status = "Сначала запустите движок Obscura.".to_owned();
            return;
        };

        let missing_tabs = (0..self.tabs.len())
            .filter(|tab_id| !self.cdp.contains_key(tab_id))
            .collect::<Vec<_>>();
        if missing_tabs.is_empty() {
            self.status = "Все вкладки уже подключены к CDP.".to_owned();
            return;
        }

        let mut errors = Vec::new();
        let mut connected = 0;
        for tab_id in missing_tabs {
            match CdpClient::connect(endpoint.clone()) {
                Ok(client) => {
                    if let Some(tab) = self.tabs.get(tab_id) {
                        if !tab.address.is_empty() {
                            client.send(CdpCommand::Navigate(tab.address.clone()));
                        }
                    }
                    self.cdp.insert(tab_id, client);
                    connected += 1;
                }
                Err(error) => errors.push(format!("Вкладка {}: {error}", tab_id + 1)),
            }
        }

        if errors.is_empty() {
            self.status = format!("Переподключено вкладок: {connected}.");
        } else {
            self.status = format!(
                "Переподключено вкладок: {connected}. Ошибки: {}",
                errors.join("; ")
            );
        }
    }

    fn poll_engine(&mut self) {
        let event = self.engine.as_ref().and_then(EngineSupervisor::try_event);
        match event {
            Some(EngineEvent::Ready { websocket_url }) => {
                self.engine_endpoint = Some(websocket_url.clone());
                self.engine_status = "Запущен · CDP готов".to_owned();
                self.status = format!("Obscura запущен: {websocket_url}");
                self.cdp.clear();
                self.page_textures.clear();
                // A fresh set of CDP clients needs a fresh screencast subscription.
                self.screencast_tab = None;
                let mut connection_errors = Vec::new();
                for tab_id in 0..self.tabs.len().min(MAX_TABS) {
                    match CdpClient::connect(websocket_url.clone()) {
                        Ok(client) => {
                            if let Some(tab) = self.tabs.get(tab_id) {
                                if !tab.address.is_empty() {
                                    client.send(CdpCommand::Navigate(tab.address.clone()));
                                }
                            }
                            self.cdp.insert(tab_id, client);
                        }
                        Err(error) => {
                            connection_errors.push(format!("Вкладка {}: {error}", tab_id + 1))
                        }
                    }
                }
                if !connection_errors.is_empty() {
                    self.status = format!(
                        "Движок запущен, но не все вкладки подключились: {}",
                        connection_errors.join("; ")
                    );
                }
            }
            Some(EngineEvent::Failed { reason }) => {
                self.engine_status = "Ошибка".to_owned();
                self.status = reason;
                self.engine = None;
                self.engine_endpoint = None;
                self.cdp.clear();
                self.page_textures.clear();
                self.screencast_tab = None;
            }
            Some(EngineEvent::Stopped) => {
                self.engine_status = "Остановлен".to_owned();
                self.engine_endpoint = None;
                self.engine = None;
                self.cdp.clear();
                self.page_textures.clear();
                self.screencast_tab = None;
            }
            None => {}
        }
    }

    fn sync_active_screencast(&mut self) {
        if self.screencast_tab == Some(self.active_tab) {
            return;
        }

        if let Some(previous_tab) = self.screencast_tab.take() {
            if let Some(client) = self.cdp.get(&previous_tab) {
                client.send(CdpCommand::SetScreencast(false));
                client.clear_latest_frame();
            }
        }

        // Keep only the visible page texture resident; inactive tabs recreate it
        // from their next screencast frame when selected again.
        self.page_textures
            .retain(|tab_id, _| *tab_id == self.active_tab);

        if let Some(client) = self.cdp.get(&self.active_tab) {
            client.send(CdpCommand::SetScreencast(true));
            self.screencast_tab = Some(self.active_tab);
        }
    }

    fn poll_cdp(&mut self, ctx: &egui::Context) {
        let active_tab = self.active_tab;
        let tab_ids = self.cdp.keys().copied().collect::<Vec<_>>();
        let mut closed_tabs = Vec::new();

        for tab_id in tab_ids {
            let latest_frame = if tab_id == active_tab {
                self.cdp.get(&tab_id).and_then(CdpClient::take_latest_frame)
            } else {
                None
            };
            if let Some(bytes) = latest_frame {
                if let Ok(decoded) = image::load_from_memory(&bytes) {
                    let rgba = decoded.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    if let Some(texture) = self.page_textures.get_mut(&tab_id) {
                        texture.set(color_image, egui::TextureOptions::LINEAR);
                    } else {
                        self.page_textures.insert(
                            tab_id,
                            ctx.load_texture(
                                format!("obscura-page-{tab_id}"),
                                color_image,
                                egui::TextureOptions::LINEAR,
                            ),
                        );
                    }
                    if tab_id == active_tab {
                        self.status = "Страница отображается · кадр получен".to_owned();
                        ctx.request_repaint();
                    }
                }
            }

            loop {
                let event = self.cdp.get(&tab_id).and_then(CdpClient::try_event);
                match event {
                    Some(CdpEvent::Connected) => {
                        if tab_id == active_tab {
                            self.status =
                                "CDP подключён. Ожидается первый кадр страницы.".to_owned();
                        }
                    }
                    Some(CdpEvent::PageInfo { url, title }) => {
                        if url == "about:blank" {
                            if let Some(tab) = self.tabs.get_mut(tab_id) {
                                tab.address = url.clone();
                                tab.title = "Новая вкладка".to_owned();
                            }
                            if tab_id == self.active_tab {
                                self.address_input = url;
                            }
                            self.persist_session();
                        } else if let Some(address) = normalize_address(&url, &self.search_provider)
                        {
                            if let Some(tab) = self.tabs.get_mut(tab_id) {
                                tab.address = address.clone();
                                tab.title = if title.trim().is_empty() {
                                    address.clone()
                                } else {
                                    title.clone()
                                };
                            }
                            if tab_id == self.active_tab {
                                self.address_input = address.clone();
                            }
                            let history_title = if title.trim().is_empty() {
                                address.as_str()
                            } else {
                                title.as_str()
                            };
                            if self.history.first() != Some(&address) {
                                self.history.insert(0, address.clone());
                                self.history.truncate(200);
                                if let Some(storage) = &self.storage {
                                    if let Err(error) = storage.add_history(&address, history_title)
                                    {
                                        tracing::warn!("Failed to save page history: {error:#}");
                                    }
                                }
                            } else if let Some(storage) = &self.storage {
                                if let Err(error) =
                                    storage.update_latest_history_title(&address, history_title)
                                {
                                    tracing::warn!(
                                        "Failed to update page title in history: {error:#}"
                                    );
                                }
                            }
                            self.persist_session();
                        }
                    }
                    Some(CdpEvent::DownloadCompleted {
                        filename,
                        path,
                        size,
                    }) => {
                        let download = DownloadRecord {
                            filename: filename.clone(),
                            path,
                            size,
                        };
                        if let Some(storage) = &self.storage {
                            if let Err(error) = storage.add_download(&download) {
                                tracing::warn!("Failed to persist download record: {error:#}");
                            }
                        }
                        self.downloads.insert(0, download);
                        self.downloads.truncate(100);
                        self.status = format!("Загрузка завершена: {filename}");
                    }
                    Some(CdpEvent::DownloadFailed { filename, reason }) => {
                        self.status = format!("Не удалось загрузить {filename}: {reason}");
                    }
                    Some(CdpEvent::Failed(reason)) => {
                        if tab_id == active_tab {
                            self.status = reason;
                        }
                        closed_tabs.push(tab_id);
                        break;
                    }
                    Some(CdpEvent::Closed) => {
                        if tab_id == active_tab {
                            self.status = "CDP-соединение вкладки закрыто.".to_owned();
                        }
                        closed_tabs.push(tab_id);
                        break;
                    }
                    None => break,
                }
            }
        }

        for tab_id in closed_tabs {
            self.cdp.remove(&tab_id);
            self.page_textures.remove(&tab_id);
            // Do not keep a stale active-tab marker after its CDP worker exits.
            // Otherwise a later reconnect can skip SetScreencast(true).
            if self.screencast_tab == Some(tab_id) {
                self.screencast_tab = None;
            }
        }
    }

    fn stop_engine(&mut self) {
        if let Some(engine) = &self.engine {
            engine.stop();
        }
        self.engine_status = "Остановка…".to_owned();
        self.engine_endpoint = None;
        self.cdp.clear();
        self.page_textures.clear();
        self.screencast_tab = None;
    }

    fn sync_address_from_tab(&mut self) {
        self.address_input = self
            .tabs
            .get(self.active_tab)
            .map(|tab| tab.address.clone())
            .unwrap_or_default();
    }

    fn persist_session(&self) {
        if let Some(storage) = &self.storage {
            let tabs = self
                .tabs
                .iter()
                .map(|tab| (tab.title.clone(), tab.address.clone()))
                .collect::<Vec<_>>();
            if let Err(error) = storage.save_session(&tabs, self.active_tab) {
                tracing::warn!("Failed to persist browser session: {error:#}");
            }
        }
    }
}

impl eframe::App for ObscuraApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // A single warm, layered visual language across native egui controls.
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = egui::Color32::from_rgb(28, 25, 33);
        visuals.window_fill = egui::Color32::from_rgb(39, 34, 45);
        visuals.extreme_bg_color = egui::Color32::from_rgb(23, 21, 28);
        visuals.faint_bg_color = egui::Color32::from_rgb(47, 41, 52);
        visuals.selection.bg_fill = egui::Color32::from_rgb(75, 55, 75);
        visuals.selection.stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(151, 108, 139));
        visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(43, 38, 48);
        visuals.widgets.noninteractive.bg_stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(67, 57, 72));
        visuals.widgets.noninteractive.fg_stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(220, 213, 224));
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(49, 42, 54);
        visuals.widgets.inactive.bg_stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(83, 68, 87));
        visuals.widgets.inactive.fg_stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(229, 222, 232));
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(67, 53, 70);
        visuals.widgets.hovered.bg_stroke =
            egui::Stroke::new(1.2_f32, egui::Color32::from_rgb(119, 215, 188));
        visuals.widgets.hovered.fg_stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(248, 243, 249));
        visuals.widgets.active.bg_fill = egui::Color32::from_rgb(78, 57, 76);
        visuals.widgets.active.bg_stroke =
            egui::Stroke::new(1.4_f32, egui::Color32::from_rgb(151, 108, 139));
        visuals.widgets.open.bg_fill = egui::Color32::from_rgb(57, 46, 61);
        visuals.widgets.open.bg_stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(119, 215, 188));
        ctx.set_visuals(visuals);
        ctx.style_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(11.0, 7.0);
            style.visuals.window_rounding = egui::Rounding::same(16.0);
        });

        self.poll_engine();
        self.poll_cdp(ctx);

        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            if self.restore_confirmation.is_some() {
                self.restore_confirmation = None;
            } else if self.settings_open {
                self.settings_open = false;
            } else if self.recovery_window_open {
                self.recovery_window_open = false;
            }
        }

        let shortcuts = ctx.input(|input| {
            (
                input.modifiers.ctrl && input.key_pressed(egui::Key::L),
                input.modifiers.ctrl && input.key_pressed(egui::Key::T),
                input.modifiers.ctrl && input.key_pressed(egui::Key::W),
                input.modifiers.ctrl && input.key_pressed(egui::Key::R),
                input.modifiers.alt && input.key_pressed(egui::Key::ArrowLeft),
                input.modifiers.alt && input.key_pressed(egui::Key::ArrowRight),
                input.modifiers.ctrl && !input.modifiers.shift && input.key_pressed(egui::Key::Tab),
                input.modifiers.ctrl && input.modifiers.shift && input.key_pressed(egui::Key::Tab),
                input.modifiers.ctrl && input.key_pressed(egui::Key::Num1),
                input.modifiers.ctrl && input.key_pressed(egui::Key::Num2),
                input.modifiers.ctrl && input.key_pressed(egui::Key::Num3),
                input.modifiers.ctrl && input.key_pressed(egui::Key::Num4),
                input.modifiers.ctrl && input.key_pressed(egui::Key::D),
            )
        });
        if shortcuts.0 {
            self.address_focus = true;
        }
        if shortcuts.1 {
            self.new_tab();
        }
        if shortcuts.2 {
            self.close_tab(self.active_tab);
        }
        if shortcuts.3 {
            if let Some(cdp) = self.cdp.get(&self.active_tab) {
                cdp.send(CdpCommand::Reload);
            }
        }
        if shortcuts.4 {
            if let Some(cdp) = self.cdp.get(&self.active_tab) {
                cdp.send(CdpCommand::Back);
            }
        }
        if shortcuts.5 {
            if let Some(cdp) = self.cdp.get(&self.active_tab) {
                cdp.send(CdpCommand::Forward);
            }
        }
        if shortcuts.6 && !self.tabs.is_empty() {
            self.active_tab = (self.active_tab + 1) % self.tabs.len();
            self.sync_address_from_tab();
            self.persist_session();
        }
        if shortcuts.7 && !self.tabs.is_empty() {
            self.active_tab = (self.active_tab + self.tabs.len() - 1) % self.tabs.len();
            self.sync_address_from_tab();
            self.persist_session();
        }
        for (index, pressed) in [shortcuts.8, shortcuts.9, shortcuts.10, shortcuts.11]
            .into_iter()
            .enumerate()
        {
            if pressed && index < self.tabs.len() {
                self.active_tab = index;
                self.sync_address_from_tab();
                self.persist_session();
            }
        }

        if shortcuts.12 {
            self.toggle_current_bookmark();
        }
        self.sync_active_screencast();

        egui::TopBottomPanel::top("browser_chrome")
            .frame(
                egui::Frame::default()
                    .fill(egui::Color32::from_rgb(31, 27, 37))
                    .inner_margin(egui::Margin::symmetric(14.0, 9.0)),
            )
            .show(ctx, |ui| {
                let mut tab_to_close = None;
                ui.horizontal(|ui| {
                    ui.add_space(3.0);
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(42, 53, 54))
                        .rounding(egui::Rounding::same(9.0))
                        .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("O")
                                    .size(16.0)
                                    .strong()
                                    .color(egui::Color32::from_rgb(119, 215, 188)),
                            );
                        });
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("OBSCURA")
                                .size(10.5)
                                .strong()
                                .color(egui::Color32::from_rgb(239, 232, 241)),
                        );
                        ui.label(
                            egui::RichText::new("BROWSER")
                                .size(8.0)
                                .strong()
                                .color(egui::Color32::from_rgb(126, 181, 164)),
                        );
                    });
                    ui.add_space(8.0);
                    egui::ScrollArea::horizontal()
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for index in 0..self.tabs.len() {
                                    let (title, tooltip, selected) = {
                                        let tab = &self.tabs[index];
                                        (
                                            tab.title.chars().take(24).collect::<String>(),
                                            format!("{}\n{}", tab.title, tab.address),
                                            index == self.active_tab,
                                        )
                                    };
                                    let tab_fill = if selected {
                                        egui::Color32::from_rgb(64, 49, 65)
                                    } else {
                                        egui::Color32::from_rgb(39, 35, 45)
                                    };
                                    let tab_stroke = if selected {
                                        egui::Color32::from_rgb(151, 108, 139)
                                    } else {
                                        egui::Color32::from_rgb(70, 58, 72)
                                    };
                                    egui::Frame::default()
                                        .fill(tab_fill)
                                        .stroke(egui::Stroke::new(
                                            if selected { 1.2_f32 } else { 0.7_f32 },
                                            tab_stroke,
                                        ))
                                        .rounding(egui::Rounding::same(11.0))
                                        .inner_margin(egui::Margin::symmetric(11.0, 7.0))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let dot = if selected { "●" } else { "○" };
                                                let response = ui
                                                    .selectable_label(
                                                        selected,
                                                        egui::RichText::new(format!(
                                                            "{dot}  {title}"
                                                        ))
                                                        .size(12.5)
                                                        .strong()
                                                        .color(if selected {
                                                            egui::Color32::from_rgb(248, 242, 247)
                                                        } else {
                                                            egui::Color32::from_rgb(177, 174, 187)
                                                        }),
                                                    )
                                                    .on_hover_text(tooltip);
                                                if response.clicked() {
                                                    self.active_tab = index;
                                                    self.sync_address_from_tab();
                                                    self.persist_session();
                                                }
                                                if ui
                                                    .small_button(
                                                        egui::RichText::new("×").size(15.0),
                                                    )
                                                    .on_hover_text("Закрыть вкладку")
                                                    .clicked()
                                                {
                                                    tab_to_close = Some(index);
                                                }
                                            });
                                        });
                                }
                            });
                        });
                    if self.tabs.len() < MAX_TABS
                        && ui
                            .add_sized(
                                [38.0, 34.0],
                                egui::Button::new(
                                    egui::RichText::new("+")
                                        .size(21.0)
                                        .color(egui::Color32::from_rgb(211, 192, 211)),
                                )
                                .fill(egui::Color32::from_rgb(53, 45, 58)),
                            )
                            .on_hover_text("Новая вкладка · Ctrl+T")
                            .clicked()
                    {
                        self.new_tab();
                    }
                });
                if let Some(index) = tab_to_close {
                    self.close_tab(index);
                }

                ui.add_space(9.0);
                ui.horizontal(|ui| {
                    let nav_button = |ui: &mut egui::Ui, glyph: &str, hint: &str| {
                        ui.add_sized(
                            [36.0, 34.0],
                            egui::Button::new(
                                egui::RichText::new(glyph)
                                    .size(18.0)
                                    .color(egui::Color32::from_rgb(204, 199, 211)),
                            )
                            .fill(egui::Color32::from_rgb(43, 39, 49)),
                        )
                        .on_hover_text(hint)
                    };
                    if nav_button(ui, "←", "Назад").clicked() {
                        if let Some(cdp) = self.cdp.get(&self.active_tab) {
                            cdp.send(CdpCommand::Back);
                        }
                    }
                    if nav_button(ui, "→", "Вперёд").clicked() {
                        if let Some(cdp) = self.cdp.get(&self.active_tab) {
                            cdp.send(CdpCommand::Forward);
                        }
                    }
                    if nav_button(ui, "↻", "Обновить").clicked() {
                        if let Some(cdp) = self.cdp.get(&self.active_tab) {
                            cdp.send(CdpCommand::Reload);
                        }
                    }

                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(24, 22, 31))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(93, 76, 98),
                        ))
                        .rounding(egui::Rounding::same(15.0))
                        .inner_margin(egui::Margin::symmetric(13.0, 5.0))
                        .show(ui, |ui| {
                            ui.set_min_height(34.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("⌕")
                                        .size(21.0)
                                        .color(egui::Color32::from_rgb(124, 211, 188)),
                                );
                                let address = ui.add(
                                    egui::TextEdit::singleline(&mut self.address_input)
                                        .hint_text("Введите адрес или найдите что-нибудь")
                                        .desired_width(ui.available_width().max(180.0))
                                        .margin(egui::vec2(5.0, 7.0))
                                        .frame(false),
                                );
                                if self.address_focus {
                                    address.request_focus();
                                    self.address_focus = false;
                                }
                                if address.lost_focus()
                                    && ui.input(|input| input.key_pressed(egui::Key::Enter))
                                {
                                    self.navigate();
                                }
                            });
                        });

                    if nav_button(ui, "☆", "Добавить или удалить закладку · Ctrl+D").clicked()
                    {
                        self.toggle_current_bookmark();
                    }
                    if nav_button(ui, "↓", "Загрузки").clicked() {
                        self.sidebar_open = true;
                    }
                    if nav_button(ui, "☰", "Настройки и управление").clicked()
                    {
                        self.settings_open = true;
                    }
                });
            });

        egui::SidePanel::left("navigation_rail")
            .resizable(false)
            .exact_width(58.0)
            .frame(
                egui::Frame::default()
                    .fill(egui::Color32::from_rgb(31, 27, 37))
                    .inner_margin(egui::Margin::symmetric(7.0, 14.0)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    let nav_button = |ui: &mut egui::Ui, glyph: &str, hint: &str, active: bool| {
                        ui.add_sized(
                            [40.0, 40.0],
                            egui::Button::new(egui::RichText::new(glyph).size(19.0).color(
                                if active {
                                    egui::Color32::from_rgb(126, 220, 193)
                                } else {
                                    egui::Color32::from_rgb(177, 171, 190)
                                },
                            ))
                            .fill(if active {
                                egui::Color32::from_rgb(64, 49, 65)
                            } else {
                                egui::Color32::from_rgb(39, 35, 45)
                            }),
                        )
                        .on_hover_text(hint)
                    };
                    if nav_button(ui, "⌂", "Домашняя страница", false).clicked() {
                        self.address_input = self.home_url.clone();
                        self.navigate();
                    }
                    ui.add_space(8.0);
                    if nav_button(ui, "☆", "Закладки и библиотека", self.sidebar_open).clicked()
                    {
                        self.sidebar_open = !self.sidebar_open;
                    }
                    if nav_button(ui, "◷", "История просмотров", false).clicked()
                    {
                        self.sidebar_open = true;
                    }
                    if nav_button(ui, "↓", "Загрузки", false).clicked() {
                        self.sidebar_open = true;
                    }
                    ui.add_space(8.0);
                    if nav_button(ui, "⚙", "Настройки", false).clicked() {
                        self.settings_open = true;
                    }
                });
            });

        if self.sidebar_open {
            egui::SidePanel::left("sidebar")
                .frame(
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(39, 34, 45))
                        .inner_margin(egui::Margin::same(14.0)),
                )
                .resizable(true)
                .default_width(224.0)
                .width_range(190.0..=300.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                        egui::Frame::default()
                            .fill(egui::Color32::from_rgb(53, 43, 57))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgb(100, 73, 100),
                            ))
                            .rounding(egui::Rounding::same(12.0))
                            .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("OBSCURA  /  БИБЛИОТЕКА")
                                            .size(11.0)
                                            .strong()
                                            .color(egui::Color32::from_rgb(151, 222, 198)),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .small_button("×")
                                                .on_hover_text("Закрыть панель")
                                                .clicked()
                                            {
                                                self.sidebar_open = false;
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(14.0);
                        egui::Frame::default()
                            .fill(egui::Color32::from_rgb(47, 40, 51))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgb(78, 62, 82),
                            ))
                            .rounding(egui::Rounding::same(11.0))
                            .inner_margin(egui::Margin::symmetric(11.0, 10.0))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("ТВОЁ ПРОСТРАНСТВО")
                                        .size(9.5)
                                        .strong()
                                        .color(egui::Color32::from_rgb(151, 222, 198)),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new("Всё важное — рядом")
                                        .size(13.0)
                                        .strong()
                                        .color(egui::Color32::from_rgb(239, 233, 241)),
                                );
                                ui.label(
                                    egui::RichText::new("Сохранённые страницы, история и файлы.")
                                        .size(10.5)
                                        .color(egui::Color32::from_rgb(174, 164, 180)),
                                );
                            });
                        ui.add_space(12.0);
                        let bookmarks = self.bookmarks.clone();
                        ui.collapsing(format!("Закладки ({})", bookmarks.len()), |ui| {
                            let mut remove_bookmark = None;
                            for address in bookmarks.iter().take(20) {
                                let label = address.chars().take(30).collect::<String>();
                                ui.horizontal(|ui| {
                                    if ui.small_button(label).clicked() {
                                        self.address_input = address.clone();
                                        self.navigate();
                                    }
                                    if ui
                                        .small_button("×")
                                        .on_hover_text("Удалить закладку")
                                        .clicked()
                                    {
                                        remove_bookmark = Some(address.clone());
                                    }
                                });
                            }
                            if let Some(address) = remove_bookmark {
                                if let Some(storage) = &self.storage {
                                    match storage.remove_bookmark(&address) {
                                        Ok(()) => {
                                            self.bookmarks.retain(|item| item != &address);
                                            self.status = "Закладка удалена.".to_owned();
                                        }
                                        Err(error) => {
                                            self.status =
                                                format!("Не удалось удалить закладку: {error}")
                                        }
                                    }
                                }
                            }
                        });
                        let history = self.history.clone();
                        ui.collapsing(format!("История ({})", history.len()), |ui| {
                            for address in history.iter().take(20) {
                                let label = address.chars().take(30).collect::<String>();
                                if ui.small_button(label).clicked() {
                                    self.address_input = address.clone();
                                    self.navigate();
                                }
                            }
                            if !history.is_empty() && ui.small_button("Очистить историю").clicked()
                            {
                                if let Some(storage) = &self.storage {
                                    match storage.clear_history() {
                                        Ok(()) => {
                                            self.history.clear();
                                            self.status = "История очищена.".to_owned();
                                        }
                                        Err(error) => {
                                            self.status =
                                                format!("Не удалось очистить историю: {error}")
                                        }
                                    }
                                } else {
                                    self.history.clear();
                                    self.status =
                                    "Локальное хранилище недоступно; очищена только история в памяти."
                                        .to_owned();
                                }
                            }
                        });
                        let downloads = self.downloads.clone();
                        ui.collapsing(format!("Загрузки ({})", downloads.len()), |ui| {
                            if downloads.is_empty() {
                                ui.small("Здесь появятся файлы, загруженные со страниц.");
                            }
                            for download in downloads.iter().take(12) {
                                ui.horizontal(|ui| {
                                    let label = download.filename.chars().take(18).collect::<String>();
                                    ui.label(label).on_hover_text(&download.path);
                                    ui.small(format_download_size(download.size));
                                    if ui
                                        .small_button("↗")
                                        .on_hover_text("Показать файл в папке")
                                        .clicked()
                                    {
                                        if let Err(error) = reveal_download(&download.path) {
                                            self.status = error;
                                        }
                                    }
                                });
                            }
                            if ui.button("Открыть папку загрузок").clicked() {
                                match download_directory() {
                                    Ok(path) => {
                                        if let Err(error) =
                                            Command::new("explorer.exe").arg(path).spawn()
                                        {
                                            self.status =
                                                format!("Не удалось открыть папку загрузок: {error}");
                                        }
                                    }
                                    Err(error) => self.status = error,
                                }
                            }
                            ui.small(
                                "Автосохранение вложений до 50 МБ с Content-Disposition: attachment.",
                            );
                        });
                        ui.add_space(12.0);
                        egui::Frame::default()
                            .fill(egui::Color32::from_rgb(48, 42, 53))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgb(91, 72, 94),
                            ))
                            .rounding(egui::Rounding::same(12.0))
                            .inner_margin(egui::Margin::same(11.0))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("ДВИЖОК OBSCURA")
                                        .size(9.5)
                                        .strong()
                                        .color(egui::Color32::from_rgb(151, 222, 198)),
                                );
                                let engine_color = if self.engine_endpoint.is_some() {
                                    egui::Color32::from_rgb(123, 218, 185)
                                } else if self.engine_status == "Ошибка" {
                                    egui::Color32::from_rgb(232, 133, 139)
                                } else {
                                    egui::Color32::from_rgb(221, 171, 111)
                                };
                                ui.add_space(5.0);
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("●").color(engine_color));
                                    ui.label(
                                        egui::RichText::new(&self.engine_status)
                                            .strong()
                                            .color(engine_color),
                                    );
                                });
                                ui.add_space(5.0);
                                if self.engine.is_none() {
                                    if ui.button("Запустить движок").clicked() {
                                        self.start_engine();
                                    }
                                } else if ui.button("Остановить движок").clicked() {
                                    self.stop_engine();
                                }
                                if let Some(endpoint) = &self.engine_endpoint {
                                    ui.add_space(4.0);
                                    ui.small("Локальный CDP endpoint");
                                    ui.label(
                                        egui::RichText::new(endpoint)
                                            .size(10.0)
                                            .color(egui::Color32::from_rgb(190, 181, 194)),
                                    );
                                    ui.small(format!(
                                        "Вкладок подключено: {} / {}",
                                        self.cdp.len(),
                                        self.tabs.len()
                                    ));
                                    if self.cdp.len() < self.tabs.len()
                                        && ui.button("Переподключить вкладки").clicked()
                                    {
                                        self.reconnect_missing_tabs();
                                    }
                                }
                                ui.add_space(3.0);
                                ui.small(
                                    egui::RichText::new("Версия движка 0.2.9")
                                        .color(egui::Color32::from_rgb(151, 139, 156)),
                                );
                            });
                    });
            });
        }

        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                egui::Frame::default()
                    .fill(egui::Color32::from_rgb(29, 26, 34))
                    .inner_margin(egui::Margin::symmetric(13.0, 6.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let status_color = if self.engine_endpoint.is_some() {
                        egui::Color32::from_rgb(123, 218, 185)
                    } else {
                        egui::Color32::from_rgb(188, 166, 190)
                    };
                    ui.label(egui::RichText::new("●").size(9.0).color(status_color));
                    ui.label(
                        egui::RichText::new(&self.status)
                            .size(11.5)
                            .color(egui::Color32::from_rgb(195, 190, 201)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new("OBSCURA  •  PRIVATE BY DESIGN")
                                .size(9.0)
                                .strong()
                                .color(egui::Color32::from_rgb(137, 119, 143)),
                        );
                    });
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(texture) = self.page_textures.get(&self.active_tab) {
                let available = ui.available_size();
                let response = ui.add(
                    egui::Image::new((texture.id(), available))
                        .fit_to_exact_size(available)
                        .sense(egui::Sense::click_and_drag()),
                );
                if response.clicked() {
                    response.request_focus();
                }
                let page_rect = response.rect;
                let page_has_focus = response.has_focus();
                let events = ctx.input(|input| input.events.clone());
                for event in events {
                    match event {
                        egui::Event::PointerMoved(pos) if page_rect.contains(pos) => {
                            if let Some(cdp) = self.cdp.get(&self.active_tab) {
                                let (x, y) = page_coordinates(page_rect, pos);
                                cdp.send(CdpCommand::MouseMoved { x, y });
                            }
                        }
                        egui::Event::PointerButton {
                            pos,
                            button,
                            pressed,
                            ..
                        } if page_rect.contains(pos) => {
                            if let Some(cdp) = self.cdp.get(&self.active_tab) {
                                let (x, y) = page_coordinates(page_rect, pos);
                                let button = match button {
                                    egui::PointerButton::Primary => "left",
                                    egui::PointerButton::Secondary => "right",
                                    egui::PointerButton::Middle => "middle",
                                    egui::PointerButton::Extra1 => "back",
                                    egui::PointerButton::Extra2 => "forward",
                                };
                                cdp.send(CdpCommand::MouseButton {
                                    x,
                                    y,
                                    button: button.to_owned(),
                                    pressed,
                                });
                            }
                        }
                        egui::Event::MouseWheel { delta, .. } => {
                            let pointer = ctx.input(|input| input.pointer.hover_pos());
                            if let (Some(pos), Some(cdp)) =
                                (pointer, self.cdp.get(&self.active_tab))
                            {
                                if page_rect.contains(pos) {
                                    let (x, y) = page_coordinates(page_rect, pos);
                                    cdp.send(CdpCommand::Wheel {
                                        x,
                                        y,
                                        delta_x: delta.x as f64,
                                        delta_y: delta.y as f64,
                                    });
                                }
                            }
                        }
                        egui::Event::Text(text) if page_has_focus => {
                            if let Some(cdp) = self.cdp.get(&self.active_tab) {
                                cdp.send(CdpCommand::InsertText(text));
                            }
                        }
                        egui::Event::Key {
                            key,
                            pressed,
                            modifiers,
                            ..
                        } if page_has_focus => {
                            let browser_shortcut = (modifiers.ctrl
                                && matches!(
                                    key,
                                    egui::Key::L
                                        | egui::Key::T
                                        | egui::Key::W
                                        | egui::Key::R
                                        | egui::Key::D
                                        | egui::Key::Tab
                                        | egui::Key::Num1
                                        | egui::Key::Num2
                                        | egui::Key::Num3
                                        | egui::Key::Num4
                                ))
                                || (modifiers.alt
                                    && matches!(key, egui::Key::ArrowLeft | egui::Key::ArrowRight));
                            if !browser_shortcut {
                                if let (Some((key, code, windows_virtual_key_code)), Some(cdp)) =
                                    (map_key(key), self.cdp.get(&self.active_tab))
                                {
                                    cdp.send(CdpCommand::Key {
                                        key,
                                        code,
                                        windows_virtual_key_code,
                                        pressed,
                                    });
                                }
                            }
                        }
                        _ => {}
                    }
                }
            } else {
                let bookmarks = self.bookmarks.iter().take(6).cloned().collect::<Vec<_>>();
                let panel = egui::Color32::from_rgb(43, 39, 48);
                let raised = egui::Color32::from_rgb(55, 48, 59);
                let accent = egui::Color32::from_rgb(119, 215, 188);
                let muted = egui::Color32::from_rgb(185, 177, 190);
                let canvas = ui.max_rect();
                let painter = ui.painter();
                painter.rect_filled(
                    canvas,
                    egui::Rounding::same(0.0),
                    egui::Color32::from_rgb(25, 23, 30),
                );
                painter.circle_filled(
                    egui::pos2(canvas.right() - 110.0, canvas.top() + 95.0),
                    190.0,
                    egui::Color32::from_rgba_unmultiplied(75, 54, 83, 22),
                );
                painter.circle_filled(
                    egui::pos2(canvas.left() + 95.0, canvas.bottom() - 55.0),
                    150.0,
                    egui::Color32::from_rgba_unmultiplied(53, 119, 103, 16),
                );

                egui::Frame::default()
                    .fill(egui::Color32::from_rgb(25, 23, 30))
                    .inner_margin(egui::Margin::same(24.0))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space((ui.available_height() * 0.13).clamp(34.0, 104.0));
                            ui.label(
                                egui::RichText::new("A CALMER PLACE TO START")
                                    .size(11.0)
                                    .strong()
                                    .color(accent),
                            );
                            ui.add_space(18.0);
                            egui::Frame::default()
                                .fill(egui::Color32::from_rgb(48, 42, 54))
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    egui::Color32::from_rgb(105, 82, 111),
                                ))
                                .rounding(egui::Rounding::same(18.0))
                                .inner_margin(egui::Margin::same(13.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new("◈")
                                            .size(30.0)
                                            .color(accent),
                                    );
                                });
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new("Веб начинается с ясности")
                                    .size(30.0)
                                    .strong()
                                    .color(egui::Color32::from_rgb(241, 244, 248)),
                            );
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new("Ваши сайты, закладки и история — в одном месте.")
                                    .size(14.0)
                                    .color(muted),
                            );
                            ui.add_space(30.0);

                            egui::Frame::default()
                                .fill(panel)
                                .stroke(egui::Stroke::new(
            1.0_f32, egui::Color32::from_rgb(86, 67, 87)))
                                .rounding(egui::Rounding::same(16.0))
                                .inner_margin(egui::Margin::symmetric(16.0, 10.0))
                                .show(ui, |ui| {
                                    ui.set_max_width(700.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("⌕")
                                                .size(24.0)
                                                .color(accent),
                                        );
                                        let search = ui.add(
                                            egui::TextEdit::singleline(&mut self.address_input)
                                                .hint_text("Найти в интернете или ввести адрес")
                                                .desired_width(ui.available_width().max(220.0))
                                                .margin(egui::vec2(8.0, 12.0))
                                                .frame(false),
                                        );
                                        if search.lost_focus()
                                            && ui.input(|input| input.key_pressed(egui::Key::Enter))
                                        {
                                            self.navigate();
                                        }
                                        if self.address_focus {
                                            search.request_focus();
                                            self.address_focus = false;
                                        }
                                        if ui.button("Перейти  →").clicked() {
                                            self.navigate();
                                        }
                                    });
                                });

                            ui.add_space(30.0);
                            ui.set_max_width(700.0);
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center)
                                    .with_main_justify(true),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new("БЫСТРЫЙ ДОСТУП")
                                            .size(11.0)
                                            .strong()
                                            .color(muted),
                                    );
                                    ui.label(
                                        egui::RichText::new("ЛИЧНАЯ БИБЛИОТЕКА")
                                            .size(10.0)
                                            .color(accent),
                                    );
                                },
                            );
                            ui.add_space(12.0);
                            ui.horizontal_wrapped(|ui| {
                                let shortcuts = [
                                    ("✧", "Закладки", self.bookmarks.len(), "Сохранённые страницы", 0),
                                    ("◷", "История", self.history.len(), "Недавно посещённые сайты", 1),
                                    ("↓", "Загрузки", self.downloads.len(), "Файлы и документы", 2),
                                    ("⚙", "Настройки", 0, "Внешний вид и параметры", 3),
                                ];
                                for (glyph, title, count, subtitle, action) in shortcuts {
                                    let card_width = 156.0;
                                    let card = egui::Frame::default()
                                        .fill(raised)
                                        .stroke(egui::Stroke::new(
                                            1.0_f32,
                                            egui::Color32::from_rgb(86, 67, 87),
                                        ))
                                        .rounding(egui::Rounding::same(15.0))
                                        .inner_margin(egui::Margin::same(13.0))
                                        .show(ui, |ui| {
                                            ui.set_min_size(egui::vec2(card_width, 88.0));
                                            ui.vertical(|ui| {
                                                ui.horizontal(|ui| {
                                                    egui::Frame::default()
                                                        .fill(egui::Color32::from_rgb(48, 62, 59))
                                                        .stroke(egui::Stroke::new(
                                                            1.0_f32,
                                                            egui::Color32::from_rgb(73, 111, 99),
                                                        ))
                                                        .rounding(egui::Rounding::same(9.0))
                                                        .inner_margin(egui::Margin::same(7.0))
                                                        .show(ui, |ui| {
                                                            ui.label(
                                                                egui::RichText::new(glyph)
                                                                    .size(18.0)
                                                                    .color(accent),
                                                            );
                                                        });
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(egui::Align::Center),
                                                        |ui| {
                                                            if action != 3 {
                                                                egui::Frame::default()
                                                                    .fill(egui::Color32::from_rgb(45, 40, 50))
                                                                    .rounding(egui::Rounding::same(8.0))
                                                                    .inner_margin(egui::Margin::symmetric(7.0, 3.0))
                                                                    .show(ui, |ui| {
                                                                        ui.label(
                                                                            egui::RichText::new(count.to_string())
                                                                                .size(10.5)
                                                                                .strong()
                                                                                .color(accent),
                                                                        );
                                                                    });
                                                            }
                                                        },
                                                    );
                                                });
                                                ui.add_space(8.0);
                                                ui.label(
                                                    egui::RichText::new(title)
                                                        .size(14.0)
                                                        .strong()
                                                        .color(egui::Color32::from_rgb(241, 244, 248)),
                                                );
                                                ui.label(
                                                    egui::RichText::new(subtitle)
                                                        .size(10.5)
                                                        .color(muted),
                                                );
                                            });
                                        });
                                    let response = ui.interact(
                                        card.response.rect,
                                        ui.make_persistent_id(("home_shortcut", action)),
                                        egui::Sense::click(),
                                    );
                                    if response.hovered() {
                                        ui.painter().rect_filled(
                                            card.response.rect,
                                            egui::Rounding::same(15.0),
                                            egui::Color32::from_rgba_unmultiplied(119, 215, 188, 12),
                                        );
                                        ui.painter().rect_stroke(
                                            card.response.rect,
                                            egui::Rounding::same(15.0),
                                            egui::Stroke::new(1.5_f32, accent),
                                        );
                                    }
                                    if response.clicked() {
                                        if action == 3 {
                                            self.settings_open = true;
                                        } else {
                                            self.sidebar_open = true;
                                        }
                                    }
                                }
                            });

                            ui.add_space(28.0);
                            egui::Frame::default()
                                .fill(panel)
                                .stroke(egui::Stroke::new(
            1.0_f32, egui::Color32::from_rgb(86, 67, 87)))
                                .rounding(egui::Rounding::same(14.0))
                                .inner_margin(egui::Margin::same(16.0))
                                .show(ui, |ui| {
                                    ui.set_max_width(700.0);
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(
                                                egui::RichText::new("Защита и движок Obscura")
                                                    .strong()
                                                    .color(egui::Color32::from_rgb(241, 244, 248)),
                                            );
                                            ui.add_space(4.0);
                                            ui.label(
                                                egui::RichText::new(if self.engine_endpoint.is_some() {
                                                    "Движок подключён · можно открывать страницы"
                                                } else {
                                                    "Запустите движок, чтобы начать просмотр веб-страниц"
                                                })
                                                .size(12.0)
                                                .color(muted),
                                            );
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if self.engine.is_none() {
                                                    if ui.button("Запустить движок").clicked() {
                                                        self.start_engine();
                                                    }
                                                } else {
                                                    ui.label(
                                                        egui::RichText::new(&self.engine_status)
                                                            .color(accent),
                                                    );
                                                }
                                            },
                                        );
                                    });
                                });

                            if !bookmarks.is_empty() {
                                ui.add_space(24.0);
                                ui.label(
                                    egui::RichText::new("НЕДАВНИЕ ЗАКЛАДКИ")
                                        .size(10.0)
                                        .strong()
                                        .color(muted),
                                );
                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    for (index, address) in bookmarks.iter().enumerate() {
                                        let label = address
                                            .trim_start_matches("https://")
                                            .trim_start_matches("http://")
                                            .split('/')
                                            .next()
                                            .unwrap_or(address);
                                        let chip = egui::Frame::default()
                                            .fill(egui::Color32::from_rgb(39, 35, 44))
                                            .stroke(egui::Stroke::new(
                                                1.0_f32,
                                                egui::Color32::from_rgb(75, 62, 79),
                                            ))
                                            .rounding(egui::Rounding::same(10.0))
                                            .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    egui::RichText::new(format!("↗  {label}"))
                                                        .size(12.0)
                                                        .color(egui::Color32::from_rgb(225, 220, 229)),
                                                );
                                            });
                                        let response = ui.interact(
                                            chip.response.rect,
                                            ui.make_persistent_id(("recent_bookmark", index)),
                                            egui::Sense::click(),
                                        );
                                        if response.hovered() {
                                            ui.painter().rect_filled(
                                                chip.response.rect,
                                                egui::Rounding::same(10.0),
                                                egui::Color32::from_rgba_unmultiplied(119, 215, 188, 10),
                                            );
                                            ui.painter().rect_stroke(
                                                chip.response.rect,
                                                egui::Rounding::same(10.0),
                                                egui::Stroke::new(1.2_f32, accent),
                                            );
                                        }
                                        if response.clicked() {
                                            self.address_input = address.clone();
                                            self.navigate();
                                        }
                                    }
                                });
                            }
                            ui.add_space(22.0);
                            ui.label(
                                egui::RichText::new("Защита от трекеров пока не реализована")
                                    .size(11.0)
                                    .color(muted),
                            );
                        });
                    });
            }
        });

        if self.settings_open {
            let mut backup_feedback = None;
            let mut close_settings = false;
            let backup_inventory = self.storage.as_ref().map(Storage::list_backups);
            egui::Window::new("Настройки")
                .resizable(true)
                .collapsible(false)
                .default_width(580.0)
                .frame(
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(35, 31, 41))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(91, 72, 94),
                        ))
                        .rounding(egui::Rounding::same(16.0))
                        .inner_margin(egui::Margin::same(16.0)),
                )
                .open(&mut self.settings_open)
                .show(ctx, |ui| {
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(54, 43, 58))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(105, 76, 104),
                        ))
                        .rounding(egui::Rounding::same(12.0))
                        .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("OBSCURA  /  ПЕРСОНАЛИЗАЦИЯ")
                                    .size(10.0)
                                    .strong()
                                    .color(egui::Color32::from_rgb(151, 222, 198)),
                            );
                            ui.add_space(5.0);
                            ui.heading("Настрой своё пространство");
                            ui.label(
                                egui::RichText::new(
                                    "Домашняя страница и поиск — под твоим контролем.",
                                )
                                .size(12.0)
                                .color(egui::Color32::from_rgb(190, 181, 194)),
                            );
                        });
                    ui.add_space(12.0);
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(44, 39, 50))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(75, 62, 79),
                        ))
                        .rounding(egui::Rounding::same(13.0))
                        .inner_margin(egui::Margin::same(13.0))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("Домашняя страница").strong());
                            ui.add(
                                egui::TextEdit::singleline(&mut self.home_url)
                                    .hint_text("https://example.com")
                                    .desired_width(f32::INFINITY),
                            );
                            ui.add_space(7.0);
                            egui::ComboBox::from_label("Поисковая система")
                                .selected_text(match self.search_provider.as_str() {
                                    "duckduckgo" => "DuckDuckGo",
                                    "bing" => "Bing",
                                    _ => "Google",
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.search_provider,
                                        "google".to_owned(),
                                        "Google",
                                    );
                                    ui.selectable_value(
                                        &mut self.search_provider,
                                        "duckduckgo".to_owned(),
                                        "DuckDuckGo",
                                    );
                                    ui.selectable_value(
                                        &mut self.search_provider,
                                        "bing".to_owned(),
                                        "Bing",
                                    );
                                });
                        });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add_sized(
                                [132.0, 36.0],
                                egui::Button::new(
                                    egui::RichText::new("Сохранить настройки")
                                        .strong()
                                        .color(egui::Color32::from_rgb(24, 34, 32)),
                                )
                                .fill(egui::Color32::from_rgb(119, 215, 188))
                                .rounding(egui::Rounding::same(10.0)),
                            )
                            .clicked()
                        {
                            if let Some(home) =
                                normalize_address(&self.home_url, &self.search_provider)
                            {
                                self.home_url = home;
                                if let Some(storage) = &self.storage {
                                    let result = storage
                                        .set_setting("home_url", &self.home_url)
                                        .and_then(|_| {
                                            storage.set_setting(
                                                "search_provider",
                                                &self.search_provider,
                                            )
                                        });
                                    match result {
                                        Ok(()) => {
                                            self.status = "Настройки сохранены.".to_owned();
                                            close_settings = true;
                                        }
                                        Err(error) => {
                                            self.status =
                                                format!("Не удалось сохранить настройки: {error}");
                                        }
                                    }
                                } else {
                                    self.status = "Хранилище недоступно.".to_owned();
                                }
                            } else {
                                self.status = "Укажите корректную домашнюю страницу.".to_owned();
                            }
                        }
                        if ui
                            .add_sized(
                                [88.0, 36.0],
                                egui::Button::new("Закрыть")
                                    .fill(egui::Color32::from_rgb(54, 47, 59))
                                    .rounding(egui::Rounding::same(10.0)),
                            )
                            .clicked()
                        {
                            close_settings = true;
                        }
                    });
                    ui.add_space(12.0);
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(44, 39, 50))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(75, 62, 79),
                        ))
                        .rounding(egui::Rounding::same(13.0))
                        .inner_margin(egui::Margin::same(13.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                egui::Frame::default()
                                    .fill(egui::Color32::from_rgb(48, 62, 59))
                                    .rounding(egui::Rounding::same(9.0))
                                    .inner_margin(egui::Margin::same(8.0))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new("◈")
                                                .size(18.0)
                                                .color(egui::Color32::from_rgb(126, 220, 193)),
                                        );
                                    });
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new("Защита данных")
                                            .strong()
                                            .size(15.0)
                                            .color(egui::Color32::from_rgb(241, 235, 243)),
                                    );
                                    ui.label(
                                        egui::RichText::new("Резервные копии локальной базы")
                                            .size(11.5)
                                            .color(egui::Color32::from_rgb(185, 177, 190)),
                                    );
                                });
                            });
                            ui.add_space(7.0);
                            ui.label(
                                egui::RichText::new("Копия содержит закладки, историю, настройки и сессию. Профиль движка и загруженные файлы в неё не входят.")
                                    .size(11.5)
                                    .color(egui::Color32::from_rgb(185, 177, 190)),
                            );
                        });
                    ui.add_space(8.0);
                    if ui
                        .add_sized(
                            [220.0, 36.0],
                            egui::Button::new(
                                egui::RichText::new("＋  Создать резервную копию")
                                    .strong()
                                    .color(egui::Color32::from_rgb(24, 34, 32)),
                            )
                            .fill(egui::Color32::from_rgb(119, 215, 188))
                            .rounding(egui::Rounding::same(10.0)),
                        )
                        .clicked()
                    {
                        backup_feedback = Some(match self.storage.as_ref() {
                            Some(storage) => match storage.create_backup() {
                                Ok(path) => format!(
                                    "Резервная копия создана: {}",
                                    path.file_name()
                                        .and_then(|name| name.to_str())
                                        .unwrap_or("backup")
                                ),
                                Err(error) => format!("Не удалось создать копию: {error:#}"),
                            },
                            None => "Локальное хранилище недоступно.".to_owned(),
                        });
                    }

                    match backup_inventory.as_ref() {
                        Some(Ok(backups)) if !backups.is_empty() => {
                            ui.label(format!("Найдено копий: {}", backups.len()));
                            for backup in backups.iter().rev() {
                                let filename = backup
                                    .path
                                    .file_name()
                                    .and_then(|name| name.to_str())
                                    .unwrap_or("backup");
                                let verification = match &backup.verification {
                                    BackupVerification::Verified => "Проверена",
                                    BackupVerification::MissingChecksum => "Нет SHA-256",
                                    BackupVerification::ChecksumMismatch => "SHA-256 не совпадает",
                                    BackupVerification::InvalidDatabase => "Повреждена или не SQLite",
                                    BackupVerification::Unreadable => "Не удалось прочитать",
                                };
                                let created = backup
                                    .created_at
                                    .map(|time| format!("{time:?}"))
                                    .unwrap_or_else(|| "дата неизвестна".to_owned());
                                let checksum = backup
                                    .checksum
                                    .as_deref()
                                    .map(|value| format!(" · SHA-256 {}", &value[..12]))
                                    .unwrap_or_default();
                                egui::Frame::default()
                                    .fill(egui::Color32::from_rgb(44, 39, 50))
                                    .stroke(egui::Stroke::new(
                                        1.0_f32,
                                        egui::Color32::from_rgb(75, 62, 79),
                                    ))
                                    .rounding(egui::Rounding::same(11.0))
                                    .inner_margin(egui::Margin::same(11.0))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new(filename)
                                                .strong()
                                                .color(egui::Color32::from_rgb(241, 235, 243)),
                                        );
                                        ui.add_space(3.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{created} · {} · {verification}{checksum}",
                                                format_download_size(backup.size_bytes)
                                            ))
                                            .size(11.0)
                                            .color(egui::Color32::from_rgb(185, 177, 190)),
                                        );
                                        ui.small(backup.path.display().to_string());
                                        if backup.verification == BackupVerification::Verified
                                            && ui.button("Восстановить…").clicked()
                                        {
                                            self.restore_confirmation = Some(backup.path.clone());
                                        }
                                    });
                            }
                        }
                        Some(Ok(_)) => {
                            ui.label("Резервных копий пока нет.");
                        }
                        Some(Err(error)) => {
                            ui.label(format!("Не удалось прочитать список копий: {error:#}"));
                        }
                        None => {
                            ui.label("Локальное хранилище недоступно.");
                        }
                    }
                });
            if close_settings {
                self.settings_open = false;
            }
            if let Some(feedback) = backup_feedback {
                self.status = feedback;
            }
        }

        if let Some(backup_path) = self.restore_confirmation.clone() {
            let mut confirm_restore = false;
            let mut cancel_restore = false;
            let mut confirmation_open = true;
            egui::Window::new("Подтверждение восстановления")
                .resizable(false)
                .collapsible(false)
                .open(&mut confirmation_open)
                .frame(
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(39, 34, 45))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(105, 76, 104),
                        ))
                        .rounding(egui::Rounding::same(15.0))
                        .inner_margin(egui::Margin::same(16.0)),
                )
                .show(ctx, |ui| {
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(54, 43, 58))
                        .rounding(egui::Rounding::same(11.0))
                        .inner_margin(egui::Margin::same(12.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("ЗАМЕНА ЛОКАЛЬНОЙ БАЗЫ")
                                    .size(9.5)
                                    .strong()
                                    .color(egui::Color32::from_rgb(151, 222, 198)),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new("Текущая база браузера будет заменена выбранной резервной копией.")
                                    .strong()
                                    .color(egui::Color32::from_rgb(241, 235, 243)),
                            );
                        });
                    ui.label("Перед заменой текущая база будет сохранена отдельно. Закладки, история, настройки и сохранённая сессия будут взяты из копии.");
                    ui.add_space(8.0);
                    ui.label(
                        backup_path
                            .file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or("Выбранная копия"),
                    );
                    ui.horizontal(|ui| {
                        if ui
                            .add_sized(
                                [124.0, 34.0],
                                egui::Button::new(
                                    egui::RichText::new("Восстановить")
                                        .strong()
                                        .color(egui::Color32::from_rgb(24, 34, 32)),
                                )
                                .fill(egui::Color32::from_rgb(119, 215, 188))
                                .rounding(egui::Rounding::same(9.0)),
                            )
                            .clicked()
                        {
                            confirm_restore = true;
                        }
                        if ui
                            .add_sized(
                                [88.0, 34.0],
                                egui::Button::new("Отмена")
                                    .fill(egui::Color32::from_rgb(54, 47, 59))
                                    .rounding(egui::Rounding::same(9.0)),
                            )
                            .clicked()
                        {
                            cancel_restore = true;
                        }
                    });
                });

            if cancel_restore || !confirmation_open {
                self.restore_confirmation = None;
            } else if confirm_restore {
                self.restore_confirmation = None;
                if let Some(storage) = self.storage.take() {
                    match storage.restore_backup(&backup_path) {
                        Ok(restored_storage) => {
                            self.bookmarks = restored_storage.load_bookmarks().unwrap_or_default();
                            self.history = restored_storage.load_history().unwrap_or_default();
                            self.downloads = restored_storage.load_downloads().unwrap_or_default();
                            if let Ok((saved_tabs, saved_active_tab)) =
                                restored_storage.load_session()
                            {
                                let restored_tabs = saved_tabs
                                    .into_iter()
                                    .take(MAX_TABS)
                                    .filter_map(|(title, address)| {
                                        let address =
                                            normalize_address(&address, &self.search_provider)?;
                                        Some(BrowserTab {
                                            title: if title.trim().is_empty() {
                                                address.clone()
                                            } else {
                                                title
                                            },
                                            address,
                                        })
                                    })
                                    .collect::<Vec<_>>();
                                if !restored_tabs.is_empty() {
                                    self.tabs = restored_tabs;
                                    self.active_tab =
                                        saved_active_tab.min(self.tabs.len().saturating_sub(1));
                                    self.sync_address_from_tab();
                                }
                            }
                            if let Some(engine) = self.engine.take() {
                                engine.stop();
                            }
                            self.engine_endpoint = None;
                            self.engine_status =
                                "Движок остановлен после восстановления базы.".to_owned();
                            self.cdp.clear();
                            self.page_textures.clear();
                            self.screencast_tab = None;
                            self.storage = Some(restored_storage);
                            self.status =
                                "База восстановлена. Текущая база сохранена в recovery-копии."
                                    .to_owned();
                        }
                        Err(error) => {
                            let reopen = Storage::open();
                            match reopen {
                                Ok(storage) => self.storage = Some(storage),
                                Err(reopen_error) => {
                                    self.storage = None;
                                    self.status = format!(
                                        "Восстановление не завершено: {error:#}. Повторное открытие базы также не удалось: {reopen_error:#}"
                                    );
                                }
                            }
                            if self.storage.is_some() {
                                self.status = format!(
                                    "Восстановление отменено: {error:#}. Исходная база повторно открыта."
                                );
                            }
                        }
                    }
                } else {
                    match Storage::recover_unopened_database(&backup_path) {
                        Ok(restored_storage) => {
                            self.bookmarks = restored_storage.load_bookmarks().unwrap_or_default();
                            self.history = restored_storage.load_history().unwrap_or_default();
                            self.downloads = restored_storage.load_downloads().unwrap_or_default();
                            self.storage = Some(restored_storage);
                            self.storage_error = None;
                            self.recovery_backups.clear();
                            self.status = "База восстановлена из резервной копии. Повреждённый исходный файл сохранён, если он существовал.".to_owned();
                        }
                        Err(error) => {
                            self.status = format!("Не удалось восстановить базу: {error:#}")
                        }
                    }
                }
            }
        }

        if self.storage.is_none() && self.recovery_window_open {
            let mut recovery_window_open = self.recovery_window_open;
            let mut recovered = false;
            egui::Window::new("Восстановление хранилища")
                .resizable(true)
                .collapsible(false)
                .default_width(560.0)
                .open(&mut recovery_window_open)
                .show(ctx, |ui| {
                    ui.heading("Не удалось открыть базу браузера");
                    ui.label("Браузер запущен в режиме восстановления. Обычное сохранение закладок и истории отключено, пока база не будет восстановлена.");
                    if let Some(error) = &self.storage_error {
                        ui.collapsing("Подробности ошибки", |ui| ui.label(error));
                    }
                    ui.separator();
                    ui.label("Доступные резервные копии с подтверждённой SHA-256:");
                    let verified = self.recovery_backups.iter()
                        .filter(|backup| backup.verification == BackupVerification::Verified)
                        .cloned()
                        .collect::<Vec<_>>();
                    if verified.is_empty() {
                        ui.label("Проверенных резервных копий не найдено. Исходный файл не удалён.");
                    }
                    for backup in verified.iter().rev() {
                        let filename = backup.path.file_name().and_then(|name| name.to_str()).unwrap_or("backup");
                        ui.group(|ui| {
                            ui.label(filename);
                            ui.small(format!("{} · SHA-256 подтверждён", format_download_size(backup.size_bytes)));
                            if ui.button("Восстановить из этой копии…").clicked() {
                                self.restore_confirmation = Some(backup.path.clone());
                            }
                        });
                    }
                    if ui.button("Повторить открытие базы").clicked() {
                        match Storage::open() {
                            Ok(storage) => {
                                self.bookmarks = storage.load_bookmarks().unwrap_or_default();
                                self.history = storage.load_history().unwrap_or_default();
                                self.downloads = storage.load_downloads().unwrap_or_default();
                                self.storage = Some(storage);
                                self.storage_error = None;
                                self.recovery_backups.clear();
                                recovered = true;
                                self.status = "Локальное хранилище успешно открыто.".to_owned();
                            }
                            Err(error) => self.storage_error = Some(format!("{error:#}")),
                        }
                    }
                });
            self.recovery_window_open = recovery_window_open && !recovered;
        }
    }
}

fn page_coordinates(rect: egui::Rect, pos: egui::Pos2) -> (f64, f64) {
    let width = rect.width().max(1.0);
    let height = rect.height().max(1.0);
    let x = ((pos.x - rect.left()) / width * 1280.0).clamp(0.0, 1279.0);
    let y = ((pos.y - rect.top()) / height * 720.0).clamp(0.0, 719.0);
    (x as f64, y as f64)
}

fn map_key(key: egui::Key) -> Option<(String, String, u32)> {
    let name = format!("{key:?}");
    if name.len() == 1 {
        let character = name.chars().next()?;
        return Some((
            character.to_ascii_lowercase().to_string(),
            format!("Key{character}"),
            character.to_ascii_uppercase() as u32,
        ));
    }

    let mapped = match key {
        egui::Key::Enter => ("Enter", "Enter", 13),
        egui::Key::Escape => ("Escape", "Escape", 27),
        egui::Key::Backspace => ("Backspace", "Backspace", 8),
        egui::Key::Tab => ("Tab", "Tab", 9),
        egui::Key::Space => (" ", "Space", 32),
        egui::Key::ArrowLeft => ("ArrowLeft", "ArrowLeft", 37),
        egui::Key::ArrowUp => ("ArrowUp", "ArrowUp", 38),
        egui::Key::ArrowRight => ("ArrowRight", "ArrowRight", 39),
        egui::Key::ArrowDown => ("ArrowDown", "ArrowDown", 40),
        _ => return None,
    };
    Some((mapped.0.to_owned(), mapped.1.to_owned(), mapped.2))
}

fn format_download_size(size: u64) -> String {
    if size >= 1024 * 1024 {
        format!("{:.1} МБ", size as f64 / (1024.0 * 1024.0))
    } else if size >= 1024 {
        format!("{:.0} КБ", size as f64 / 1024.0)
    } else {
        format!("{size} Б")
    }
}

fn reveal_download(path: &str) -> Result<(), String> {
    Command::new("explorer.exe")
        .arg(format!("/select,{path}"))
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Не удалось открыть файл в Проводнике: {error}"))
}
