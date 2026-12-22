use crate::cdp::{CdpClient, CdpCommand, CdpEvent};
use crate::downloads::{download_directory, DownloadRecord};
use crate::engine::{EngineEvent, EngineSupervisor};
use crate::navigation::normalize_address;
use crate::storage::{BackupInfo, BackupVerification, Storage};
use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;

const MAX_TABS: usize = 64;

#[derive(Clone)]
struct BrowserTab {
    title: String,
    address: String,
    workspace: usize,
    pinned: bool,
}

impl BrowserTab {
    fn new() -> Self {
        Self {
            title: "Новая вкладка".to_owned(),
            address: String::new(),
            workspace: 0,
            pinned: false,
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
    notes: String,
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
    sidebar_right: bool,
    compact_mode: bool,
    compact_hide_toolbar: bool,
    workspaces: Vec<String>,
    active_workspace: usize,
    workspace_rename: Option<usize>,
    workspace_name_input: String,
    tab_drag_source: Option<usize>,
    tab_search: String,
    compact_last_hover: f64,
    restore_confirmation: Option<PathBuf>,
    storage_error: Option<String>,
    recovery_backups: Vec<BackupInfo>,
    recovery_window_open: bool,
    quick_access_edit_open: bool,
    quick_access_urls: Vec<String>,
}

impl ObscuraApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals = egui::Visuals::dark();
        // Obscura / Atelier — graphite surfaces with a restrained teal accent.
        let base = egui::Color32::from_rgb(23, 26, 32); // deep graphite
        let panel = egui::Color32::from_rgb(32, 37, 45); // warm graphite
        let elevated = egui::Color32::from_rgb(39, 46, 56); // elevated charcoal
        let border = egui::Color32::from_rgb(52, 61, 73); // muted bronze border
        let primary = egui::Color32::from_rgb(241, 244, 248); // #F1F4F8
        let secondary = egui::Color32::from_rgb(161, 172, 186); // warm muted text
        let accent = egui::Color32::from_rgb(85, 197, 176); // #55C5B0
        let warm = egui::Color32::from_rgb(161, 172, 186); // muted text
        style.visuals.dark_mode = true;
        style.visuals.window_fill = egui::Color32::from_rgb(23, 26, 32);
        style.visuals.window_stroke = egui::Stroke::new(1.2_f32, border);
        style.visuals.panel_fill = base;
        style.visuals.extreme_bg_color = base;
        style.visuals.faint_bg_color = elevated;
        style.visuals.override_text_color = Some(primary);
        style.visuals.selection.bg_fill = egui::Color32::from_rgb(39, 70, 66);
        style.visuals.selection.stroke = egui::Stroke::new(2.0_f32, accent);
        style.visuals.window_stroke = egui::Stroke::new(1.0_f32, border);
        style.visuals.widgets.noninteractive.bg_fill = panel;
        style.visuals.widgets.noninteractive.rounding = egui::Rounding::same(9.0);
        style.visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, secondary);
        style.visuals.widgets.inactive.bg_fill = elevated;
        style.visuals.widgets.inactive.weak_bg_fill = egui::Color32::from_rgb(39, 46, 56);
        style.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, border);
        style.visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, primary);
        style.visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(48, 83, 79);
        style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.2_f32, accent);
        style.visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, base);
        style.visuals.widgets.active.bg_fill = egui::Color32::from_rgb(44, 91, 82);
        style.visuals.widgets.active.bg_stroke = egui::Stroke::new(1.2_f32, accent);
        style.visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, base);
        style.visuals.widgets.inactive.rounding = egui::Rounding::same(10.0);
        style.visuals.widgets.hovered.rounding = egui::Rounding::same(10.0);
        style.visuals.widgets.active.rounding = egui::Rounding::same(10.0);
        style.visuals.window_rounding = egui::Rounding::same(14.0);
        style.visuals.hyperlink_color = warm;
        style.visuals.warn_fg_color = warm;
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(9.0, 5.0);
        style.spacing.interact_size = egui::vec2(34.0, 32.0);
        style.spacing.text_edit_width = 220.0;
        style.spacing.window_margin = egui::Margin::same(18.0);
        // Bundle the exact type families from the Figma design so the UI does
        // not depend on fonts installed on the user's machine.
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "obscura_inter".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/InterVariable.ttf")),
        );
        fonts.font_data.insert(
            "obscura_jetbrains".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/JetBrainsMonoVariable.ttf")),
        );
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "obscura_inter".to_owned());
        fonts.families.entry(egui::FontFamily::Monospace).or_default().insert(0, "obscura_jetbrains".to_owned());
        // Keep a symbol fallback after the bundled text fonts for browser icons.
        if let Ok(symbol_font) = std::fs::read(r"C:\Windows\Fonts\seguisym.ttf") {
            fonts.font_data.insert(
                "obscura_symbols".to_owned(),
                egui::FontData::from_owned(symbol_font),
            );
            fonts.families.entry(egui::FontFamily::Proportional).or_default().push("obscura_symbols".to_owned());
            fonts.families.entry(egui::FontFamily::Monospace).or_default().push("obscura_symbols".to_owned());
        }
        cc.egui_ctx.set_fonts(fonts);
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
        let notes = storage
            .as_ref()
            .and_then(|storage| storage.setting("notes").ok().flatten())
            .unwrap_or_default();
        let search_provider = storage
            .as_ref()
            .and_then(|storage| storage.setting("search_provider").ok().flatten())
            .unwrap_or_else(|| "google".to_owned());
        let compact_mode = storage.as_ref().and_then(|storage| storage.setting("compact_mode").ok().flatten()).as_deref() == Some("true");
        let compact_hide_toolbar = storage.as_ref().and_then(|storage| storage.setting("compact_hide_toolbar").ok().flatten()).as_deref() == Some("true");
        let sidebar_right = storage.as_ref().and_then(|storage| storage.setting("sidebar_right").ok().flatten()).as_deref() == Some("true");
        let active_workspace = storage.as_ref().and_then(|storage| storage.setting("active_workspace").ok().flatten()).and_then(|value| value.parse::<usize>().ok()).unwrap_or(0);
        let workspaces = storage.as_ref().and_then(|storage| storage.setting("workspaces").ok().flatten()).map(|value| value.split("\u{1f}").filter(|name| !name.trim().is_empty()).map(str::to_owned).collect::<Vec<_>>()).filter(|items| !items.is_empty()).unwrap_or_else(|| vec!["General".to_owned()]);
        let quick_access_urls = storage.as_ref().and_then(|storage| storage.setting("quick_access_urls").ok().flatten()).map(|value| value.split('|').map(str::to_owned).collect::<Vec<_>>()).filter(|items| items.len() == 4).unwrap_or_else(|| vec!["https://github.com".to_owned(), "https://www.figma.com".to_owned(), "https://developer.mozilla.org".to_owned(), "about:blank".to_owned()]);
        let home_url = storage
            .as_ref()
            .and_then(|storage| storage.setting("home_url").ok().flatten())
            .and_then(|value| normalize_address(&value, &search_provider))
            .unwrap_or_else(|| "about:blank".to_owned());
        let (saved_tabs, saved_active_tab) = storage
            .as_ref()
            .and_then(|storage| storage.load_session().ok())
            .unwrap_or_default();
        let tab_metadata = storage.as_ref().and_then(|storage| storage.setting("tab_metadata").ok().flatten()).unwrap_or_default();
        let metadata = tab_metadata.split(';').map(|entry| { let mut parts = entry.split(','); (parts.next().and_then(|value| value.parse::<usize>().ok()).unwrap_or(0), parts.next() == Some("1")) }).collect::<Vec<_>>();
        let mut tabs = saved_tabs
            .into_iter()
            .take(MAX_TABS)
            .filter_map(|(title, address)| {
                let address = normalize_address(&address, &search_provider)?;
                Some(BrowserTab {
                    title: if title.trim().is_empty() { address.clone() } else { title },
                    address,
                    workspace: 0,
                    pinned: false,
                })
            })
            .collect::<Vec<_>>();
        for (index, tab) in tabs.iter_mut().enumerate() { if let Some((workspace, pinned)) = metadata.get(index) { tab.workspace = (*workspace).min(workspaces.len().saturating_sub(1)); tab.pinned = *pinned; } }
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
        let active_workspace = active_workspace.min(workspaces.len().saturating_sub(1));
        Self {
            tabs,
            active_tab,
            address_input,
            bookmarks,
            history,
            downloads,
            notes,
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
            sidebar_right,
            compact_mode,
            compact_hide_toolbar,
            workspaces,
            active_workspace,
            workspace_rename: None,
            workspace_name_input: String::new(),
            tab_drag_source: None,
            tab_search: String::new(),
            compact_last_hover: 0.0,
            restore_confirmation: None,
            storage_error,
            recovery_backups,
            recovery_window_open,
            quick_access_edit_open: false,
            quick_access_urls,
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
        if address == "about:blank" {
            // The new-tab page is rendered by the native UI. Do not ask Obscura
            // to render about:blank, otherwise its white page hides our start screen.
            self.page_textures.remove(&self.active_tab);
            self.status = "Открыта стартовая страница.".to_owned();
            return;
        }
        if let Some(cdp) = self.cdp.get(&self.active_tab) {
            cdp.send(CdpCommand::Navigate(address));
            self.status = "Переход отправлен движку Obscura.".to_owned();
        } else {
            self.status = "Адрес сохранён. Сначала подключите движок Obscura.".to_owned();
        }
    }

    fn new_tab(&mut self) {
        if self.tabs.len() >= MAX_TABS {
            self.status = format!("Достигнут предел вкладок: {MAX_TABS}.");
            return;
        }
        let tab_id = self.tabs.len();
        let mut tab = BrowserTab::new();
        tab.workspace = self.active_workspace;
        tab.address = self.home_url.clone();
        tab.workspace = self.active_workspace;
        self.tabs.push(tab);
        self.active_tab = tab_id;
        self.address_input = self.home_url.clone();
        if let Some(endpoint) = self.engine_endpoint.clone() {
            match CdpClient::connect(endpoint) {
                Ok(client) => {
                    if self.home_url != "about:blank" {
                        client.send(CdpCommand::Navigate(self.home_url.clone()));
                    }
                    self.cdp.insert(tab_id, client);
                }
                Err(error) => {
                    self.status = format!("Не удалось открыть вкладку: {error}");
                }
            }
        }
        self.persist_session();
    }

    fn close_other_tabs_in_workspace(&mut self, keep_index: usize) {
        let Some(keep_tab) = self.tabs.get(keep_index).cloned() else {
            return;
        };
        let workspace = keep_tab.workspace;
        let old_active = self.active_tab;
        let old_screencast = self.screencast_tab;
        let mut index_map = HashMap::new();
        let mut retained = Vec::new();

        for (old_index, tab) in self.tabs.drain(..).enumerate() {
            if tab.workspace != workspace || old_index == keep_index {
                index_map.insert(old_index, retained.len());
                retained.push(tab);
            }
        }

        let fallback = index_map.get(&keep_index).copied().unwrap_or(0);
        self.cdp = std::mem::take(&mut self.cdp)
            .into_iter()
            .filter_map(|(old, client)| index_map.get(&old).copied().map(|new| (new, client)))
            .collect();
        self.page_textures = std::mem::take(&mut self.page_textures)
            .into_iter()
            .filter_map(|(old, texture)| index_map.get(&old).copied().map(|new| (new, texture)))
            .collect();
        self.tabs = retained;
        self.active_tab = index_map.get(&old_active).copied().unwrap_or(fallback);
        self.active_workspace = workspace;
        self.screencast_tab = old_screencast.and_then(|old| index_map.get(&old).copied());
        self.sync_address_from_tab();
        self.persist_session();
    }

    fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return;
        }

        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);

        let remap = |old: usize| -> usize {
            if old == from {
                to
            } else if from < to && old > from && old <= to {
                old - 1
            } else if from > to && old >= to && old < from {
                old + 1
            } else {
                old
            }
        };

        self.cdp = std::mem::take(&mut self.cdp)
            .into_iter()
            .map(|(index, client)| (remap(index), client))
            .collect();
        self.page_textures = std::mem::take(&mut self.page_textures)
            .into_iter()
            .map(|(index, texture)| (remap(index), texture))
            .collect();
        self.active_tab = remap(self.active_tab);
        self.screencast_tab = self.screencast_tab.map(remap);
        self.tab_drag_source = None;
        self.persist_session();
    }

    fn close_tab(&mut self, tab_id: usize) {
        if tab_id >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 {
            self.tabs[0] = BrowserTab::new();
            self.tabs[0].workspace = self.active_workspace;
            self.tabs[0].address = self.home_url.clone();
            self.address_input = self.home_url.clone();
            self.cdp.remove(&0);
            self.page_textures.remove(&0);
            // The replacement tab gets a new CDP client, so it must start a new screencast.
            self.screencast_tab = None;
            if let Some(endpoint) = self.engine_endpoint.clone() {
                match CdpClient::connect(endpoint) {
                    Ok(client) => {
                        if self.home_url != "about:blank" {
                        client.send(CdpCommand::Navigate(self.home_url.clone()));
                    }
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
        if let Some(active) = self.tabs.get(self.active_tab) {
            self.active_workspace = active.workspace;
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
                        if !tab.address.is_empty() && tab.address != "about:blank" {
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
                                if !tab.address.is_empty() && tab.address != "about:blank" {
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

        let is_native_start_page = self
            .tabs
            .get(self.active_tab)
            .is_some_and(|tab| tab.address == "about:blank");
        if is_native_start_page {
            return;
        }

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
            let metadata = self.tabs.iter().map(|tab| format!("{},{}", tab.workspace, if tab.pinned { 1 } else { 0 })).collect::<Vec<_>>().join(";");
            if let Err(error) = storage.set_setting("tab_metadata", &metadata) { tracing::warn!("Failed to persist tab metadata: {error:#}"); }
            if let Err(error) = storage.set_setting("active_workspace", &self.active_workspace.to_string()) {
                tracing::warn!("Failed to persist active workspace: {error:#}");
            }
        }
    }
}

impl eframe::App for ObscuraApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // A single Deep Graphite visual language across native egui controls.
        // Keep the entire browser chrome and start page on the same Atelier palette.
        let mut visuals = egui::Visuals::dark();
        let base = egui::Color32::from_rgb(23, 26, 32);
        let panel = egui::Color32::from_rgb(32, 37, 45);
        let elevated = egui::Color32::from_rgb(39, 46, 56);
        let border = egui::Color32::from_rgb(52, 61, 73);
        let primary = egui::Color32::from_rgb(241, 244, 248);
        let secondary = egui::Color32::from_rgb(161, 172, 186);
        let accent = egui::Color32::from_rgb(85, 197, 176);
        visuals.panel_fill = base;
        visuals.window_fill = panel;
        visuals.window_stroke = egui::Stroke::new(1.0_f32, border);
        visuals.extreme_bg_color = base;
        visuals.faint_bg_color = elevated;
        visuals.override_text_color = Some(primary);
        visuals.text_cursor.stroke = egui::Stroke::new(1.5_f32, accent);
        visuals.selection.bg_fill = egui::Color32::from_rgb(39, 70, 66);
        visuals.selection.stroke = egui::Stroke::new(2.0_f32, accent);
        visuals.widgets.noninteractive.bg_fill = panel;
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, border);
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, secondary);
        visuals.widgets.inactive.bg_fill = elevated;
        visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, border);
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, primary);
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(48, 83, 79);
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.2_f32, accent);
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, primary);
        visuals.widgets.active.bg_fill = egui::Color32::from_rgb(44, 91, 82);
        visuals.widgets.active.bg_stroke = egui::Stroke::new(1.2_f32, accent);
        visuals.widgets.open.bg_fill = egui::Color32::from_rgb(39, 70, 66);
        visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, accent);
        visuals.window_rounding = egui::Rounding::same(16.0);
        visuals.widgets.noninteractive.rounding = egui::Rounding::same(9.0);
        visuals.widgets.inactive.rounding = egui::Rounding::same(9.0);
        visuals.widgets.hovered.rounding = egui::Rounding::same(9.0);
        visuals.widgets.active.rounding = egui::Rounding::same(9.0);
        visuals.hyperlink_color = accent;
        ctx.set_visuals(visuals);
        ctx.style_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(8.0, 5.0);
            style.visuals.window_rounding = egui::Rounding::same(16.0);
        });

        // Start the installed runtime on first launch. The old UI required users
        // to find a small engine button in the sidebar before navigation could work.
        if self.engine.is_none() && self.engine_status == "Не подключён" {
            self.start_engine();
        }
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
                input.modifiers.ctrl && input.key_pressed(egui::Key::K),
            )
        });
        if shortcuts.0 || shortcuts.13 {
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
        let workspace_tabs = self.tabs.iter().enumerate()
            .filter_map(|(index, tab)| (tab.workspace == self.active_workspace).then_some(index))
            .collect::<Vec<_>>();
        if shortcuts.6 && !workspace_tabs.is_empty() {
            let current = workspace_tabs.iter().position(|index| *index == self.active_tab).unwrap_or(0);
            self.active_tab = workspace_tabs[(current + 1) % workspace_tabs.len()];
            self.sync_address_from_tab();
            self.persist_session();
        }
        if shortcuts.7 && !workspace_tabs.is_empty() {
            let current = workspace_tabs.iter().position(|index| *index == self.active_tab).unwrap_or(0);
            self.active_tab = workspace_tabs[(current + workspace_tabs.len() - 1) % workspace_tabs.len()];
            self.sync_address_from_tab();
            self.persist_session();
        }
        for (slot, pressed) in [shortcuts.8, shortcuts.9, shortcuts.10, shortcuts.11]
            .into_iter()
            .enumerate()
        {
            if pressed {
                if let Some(index) = workspace_tabs.get(slot) {
                    self.active_tab = *index;
                    self.sync_address_from_tab();
                    self.persist_session();
                }
            }
        }

        if shortcuts.12 {
            self.toggle_current_bookmark();
        }
        self.sync_active_screencast();

        if self.compact_mode {
            let reveal_boundary = if self.sidebar_open { 360.0 } else { 72.0 };
            let screen_right = ctx.input(|input| input.screen_rect().right());
            let now = ctx.input(|input| input.time);
            let hovering_sidebar = ctx.pointer_hover_pos().is_some_and(|pos| {
                if self.sidebar_right { screen_right - pos.x <= reveal_boundary } else { pos.x <= reveal_boundary }
            });
            if hovering_sidebar {
                self.compact_last_hover = now;
                self.sidebar_open = true;
            } else if now - self.compact_last_hover > 0.24 {
                self.sidebar_open = false;
            } else if self.sidebar_open {
                ctx.request_repaint_after(std::time::Duration::from_millis(32));
            }
        }

        // Figma Deep Graphite: custom titlebar + horizontal tab strip.
        egui::TopBottomPanel::top("obscura_titlebar")
            .exact_height(36.0)
            .frame(egui::Frame::default().fill(egui::Color32::from_rgb(23, 26, 32)).inner_margin(egui::Margin::symmetric(8.0, 0.0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let brand = ui.add(egui::Label::new(
                        egui::RichText::new("◈  OBSCURA").size(13.0).strong().color(egui::Color32::from_rgb(241, 244, 248))
                    ).sense(egui::Sense::click_and_drag()));
                    if brand.drag_started() { ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag); }
                    ui.add_space(7.0);
                    ui.label(egui::RichText::new("BROWSER").size(8.5).strong().color(egui::Color32::from_rgb(161, 172, 186)));
                    ui.add_space(8.0);
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(32, 49, 48))
                        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(52, 83, 78)))
                        .rounding(egui::Rounding::same(12.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 3.0))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("● Protection active").size(9.0).color(egui::Color32::from_rgb(85, 197, 176)));
                        });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_sized([30.0, 26.0], egui::Button::new(egui::RichText::new("×").size(16.0)).fill(egui::Color32::TRANSPARENT)).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if ui.add_sized([30.0, 26.0], egui::Button::new(egui::RichText::new("□").size(12.0)).fill(egui::Color32::TRANSPARENT)).clicked() {
                            let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                        }
                        if ui.add_sized([30.0, 26.0], egui::Button::new(egui::RichText::new("—").size(14.0)).fill(egui::Color32::TRANSPARENT)).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                    });
                });
            });

        egui::TopBottomPanel::top("obscura_tab_strip")
            .exact_height(40.0)
            .frame(egui::Frame::default().fill(egui::Color32::from_rgb(23, 26, 32)).inner_margin(egui::Margin::symmetric(16.0, 4.0)))
            .show(ctx, |ui| {
                // Keep the tab strip usable when many tabs are open or the window is narrow.
                egui::ScrollArea::horizontal()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let visible = self.tabs.iter().enumerate().filter(|(_, tab)| tab.workspace == self.active_workspace).map(|(i, _)| i).collect::<Vec<_>>();
                    let mut close_tab_id = None;
                    for index in visible {
                        let selected = index == self.active_tab;
                        let label = self.tabs[index].title.chars().take(22).collect::<String>();
                        let title = if label.is_empty() || label == "about:blank" { "New tab".to_owned() } else { label };
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let tab_width = if selected { 154.0 } else { 116.0 };
                            let response = ui.add_sized([tab_width, 30.0], egui::Button::new(
                                egui::RichText::new(format!("◈  {title}")).size(11.5).color(if selected { egui::Color32::from_rgb(241,244,248) } else { egui::Color32::from_rgb(161,172,186) })
                            ).fill(if selected { egui::Color32::from_rgb(39,46,56) } else { egui::Color32::TRANSPARENT }).rounding(egui::Rounding::same(9.0)));
                            if response.clicked() {
                                self.active_tab = index;
                                self.sync_address_from_tab();
                                self.persist_session();
                            }
                            if ui.add_sized([20.0, 30.0], egui::Button::new(egui::RichText::new("×").size(14.0).color(egui::Color32::from_rgb(161,172,186)))
                                .fill(egui::Color32::TRANSPARENT).rounding(egui::Rounding::same(8.0)))
                                .on_hover_text("Close tab").clicked() {
                                close_tab_id = Some(index);
                            }
                        });
                    }
                    if let Some(index) = close_tab_id { self.close_tab(index); }
                    if ui.add_sized([30.0, 30.0], egui::Button::new(egui::RichText::new("+").size(18.0).color(egui::Color32::from_rgb(161,172,186))).fill(egui::Color32::TRANSPARENT)).clicked() {
                        self.new_tab();
                    }
                });
                    });
            });

        let show_toolbar = !self.compact_mode || !self.compact_hide_toolbar || ctx.pointer_hover_pos().is_some_and(|pos| pos.y <= 56.0);
        if show_toolbar {
        egui::TopBottomPanel::top("browser_chrome")
            .exact_height(56.0)
            .frame(
                egui::Frame::default()
                    .fill(egui::Color32::from_rgb(32, 37, 45))
                    .inner_margin(egui::Margin::symmetric(12.0, 3.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let nav_button = |ui: &mut egui::Ui, glyph: &str, hint: &str| {
                        ui.add_sized(
                            [34.0, 34.0],
                            egui::Button::new(
                                egui::RichText::new(glyph)
                                    .size(18.0)
                                    .color(egui::Color32::from_rgb(241, 244, 248)),
                            )
                            .fill(egui::Color32::from_rgb(38, 40, 49))
                                .rounding(egui::Rounding::same(10.0)),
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
                        .fill(egui::Color32::from_rgb(39, 46, 56))
                        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(52, 61, 73)))
                        .rounding(egui::Rounding::same(17.0))
                        .inner_margin(egui::Margin::symmetric(13.0, 1.0))
                        .show(ui, |ui| {
                            ui.set_min_height(38.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("⌕")
                                        .size(21.0)
                                        .color(egui::Color32::from_rgb(85, 197, 176)),
                                );
                                let address = ui.add(
                                    egui::TextEdit::singleline(&mut self.address_input)
                                        .font(egui::FontId::new(13.0, egui::FontFamily::Monospace))
                                        .hint_text("Search or enter address")
                                        .desired_width((ui.available_width() - 54.0).max(90.0))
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
                    if nav_button(ui, "◧", "Компактный режим Zen").clicked() {
                        self.compact_mode = !self.compact_mode;
                        self.sidebar_open = !self.compact_mode;
                        if let Some(storage) = &self.storage { let _ = storage.set_setting("compact_mode", if self.compact_mode { "true" } else { "false" }); }
                    }
                    if nav_button(ui, "☰", "Настройки и управление").clicked() { self.settings_open = true; }
                });
            });
        }

        let sidebar_width = if self.compact_mode { ctx.animate_value_with_time(egui::Id::new("zen-compact-sidebar-width"), if self.sidebar_open { 204.0 } else { 56.0 }, 0.18) } else { 220.0 };

        if !self.sidebar_open && !self.compact_mode {
        let rail_panel = if self.sidebar_right { egui::SidePanel::right("navigation_rail") } else { egui::SidePanel::left("navigation_rail") };
        rail_panel
            .resizable(false)
            .exact_width(56.0)
            .frame(
                egui::Frame::default()
                    .fill(egui::Color32::from_rgb(23, 26, 32))
                    .inner_margin(egui::Margin::symmetric(4.0, 8.0)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    let nav_button = |ui: &mut egui::Ui, glyph: &str, hint: &str, active: bool| {
                        ui.add_sized(
                            [36.0, 36.0],
                            egui::Button::new(egui::RichText::new(glyph).size(19.0).color(
                                if active {
                                    egui::Color32::from_rgb(85, 197, 176)
                                } else {
                                    egui::Color32::from_rgb(161, 172, 186)
                                },
                            ))
                            .fill(if active {
                                egui::Color32::from_rgb(39, 70, 66)
                            } else {
                                egui::Color32::from_rgb(36, 38, 47)
                            }),
                        )
                        .on_hover_text(hint)
                    };
                    if nav_button(ui, "⌂", "Домашняя страница", !self.page_textures.contains_key(&self.active_tab)).clicked() {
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
        }

        if self.sidebar_open || self.compact_mode {
            let mut sidebar = if self.sidebar_right {
                if self.compact_mode { egui::SidePanel::right("sidebar").exact_width(sidebar_width) } else { egui::SidePanel::right("sidebar").default_width(204.0) }
            } else if self.compact_mode {
                egui::SidePanel::left("sidebar").exact_width(sidebar_width)
            } else {
                egui::SidePanel::left("sidebar").default_width(204.0)
            };
            sidebar = sidebar.resizable(!self.compact_mode);
            sidebar
                .frame(
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(32, 37, 45))
                        .inner_margin(egui::Margin::same(8.0)),
                )
                .width_range(if self.compact_mode { 56.0..=204.0 } else { 176.0..=244.0 })
                .show(ctx, |ui| {
                    if self.compact_mode && !self.sidebar_open {
                        ui.vertical_centered(|ui| {
                            let nav_button = |ui: &mut egui::Ui, glyph: &str, hint: &str| ui.add_sized([36.0, 36.0], egui::Button::new(egui::RichText::new(glyph).size(19.0)).rounding(egui::Rounding::same(9.0))).on_hover_text(hint);
                            if nav_button(ui, "⌂", "Домашняя страница").clicked() { self.address_input = self.home_url.clone(); self.navigate(); }
                            if nav_button(ui, "☆", "Закладки").clicked() { self.sidebar_open = true; }
                            if nav_button(ui, "◷", "История").clicked() { self.sidebar_open = true; }
                            if nav_button(ui, "↓", "Загрузки").clicked() { self.sidebar_open = true; }
                            if nav_button(ui, "⚙", "Настройки").clicked() { self.settings_open = true; }
                        });
                    } else {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("WORKSPACE")
                                .size(9.0).strong().color(egui::Color32::from_rgb(161, 172, 186)));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("＋").on_hover_text("Новая вкладка · Ctrl+T").clicked() {
                                    self.new_tab();
                                }
                            });
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("РАБОЧИЕ ПРОСТРАНСТВА").size(9.0).strong().color(egui::Color32::from_rgb(161, 172, 186)));
                            if ui.small_button("＋").on_hover_text("Создать рабочее пространство").clicked() && self.workspaces.len() < 8 {
                                let name = format!("Workspace {}", self.workspaces.len() + 1);
                                self.workspaces.push(name);
                                self.active_workspace = self.workspaces.len() - 1;
                                self.new_tab();
                                if let Some(storage) = &self.storage { let _ = storage.set_setting("workspaces", &self.workspaces.join("\u{1f}")); let _ = storage.set_setting("active_workspace", &self.active_workspace.to_string()); }
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            let workspace_names = self.workspaces.clone();
                            let mut workspace_action = None;
                            for (index, name) in workspace_names.iter().enumerate() {
                                let selected = index == self.active_workspace;
                                let workspace_icons = ["◈", "◉", "✦", "⬡", "◇", "◎", "✧", "◌"];
                                let response = ui.add(egui::Button::new(egui::RichText::new(format!("{}  {}", workspace_icons[index % workspace_icons.len()], name)).size(10.5).strong()).fill(if selected { egui::Color32::from_rgb(39, 70, 66) } else { egui::Color32::from_rgb(36, 38, 47) }).rounding(egui::Rounding::same(8.0)));
                                if response.clicked() {
                                    self.active_workspace = index;
                                    if let Some(storage) = &self.storage { let _ = storage.set_setting("active_workspace", &index.to_string()); }
                                    if let Some(tab_index) = self.tabs.iter().position(|tab| tab.workspace == index) {
                                        self.active_tab = tab_index;
                                        self.sync_address_from_tab();
                                        self.persist_session();
                                    } else {
                                        self.new_tab();
                                    }
                                }
                                response.context_menu(|ui| {
                                    if ui.button("Переименовать").clicked() { workspace_action = Some((index, false)); ui.close_menu(); }
                                    if self.workspaces.len() > 1 && ui.button("Удалить пространство").clicked() { workspace_action = Some((index, true)); ui.close_menu(); }
                                });
                            }
                            if let Some((index, remove)) = workspace_action {
                                if remove {
                                    self.workspaces.remove(index);
                                    for tab in &mut self.tabs {
                                        if tab.workspace == index { tab.workspace = 0; }
                                        else if tab.workspace > index { tab.workspace -= 1; }
                                    }
                                    self.active_workspace = self.active_workspace.min(self.workspaces.len().saturating_sub(1));
                                    if let Some(tab_index) = self.tabs.iter().position(|tab| tab.workspace == self.active_workspace) {
                                        self.active_tab = tab_index;
                                        self.sync_address_from_tab();
                                    } else {
                                        self.new_tab();
                                    }
                                    if let Some(storage) = &self.storage { let _ = storage.set_setting("workspaces", &self.workspaces.join("\u{1f}")); let _ = storage.set_setting("active_workspace", &self.active_workspace.to_string()); }
                                    self.persist_session();
                                } else {
                                    self.workspace_rename = Some(index);
                                    self.workspace_name_input = self.workspaces[index].clone();
                                }
                            }
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.small_button("⌂").on_hover_text("Домашняя страница").clicked() {
                                self.address_input = self.home_url.clone();
                                self.navigate();
                            }
                            if ui.small_button("☆").on_hover_text("Добавить или удалить закладку").clicked() {
                                self.toggle_current_bookmark();
                            }
                            if ui.small_button("⚙").on_hover_text("Настройки").clicked() {
                                self.settings_open = true;
                            }
                            if ui.small_button("‹").on_hover_text("Свернуть боковую панель").clicked() {
                                self.sidebar_open = false;
                            }
                        });
                        ui.add_space(8.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.tab_search)
                                .hint_text("Поиск по вкладкам")
                                .desired_width(f32::INFINITY),
                        );
                        let essentials = self.bookmarks.iter().take(5).cloned().collect::<Vec<_>>();
                        if !essentials.is_empty() {
                            ui.label(
                                egui::RichText::new("ИЗБРАННОЕ")
                                    .size(9.0)
                                    .strong()
                                    .color(egui::Color32::from_rgb(161, 172, 186)),
                            );
                            ui.add_space(5.0);
                            ui.horizontal_wrapped(|ui| {
                                for address in essentials {
                                    let label = address
                                        .trim_start_matches("https://")
                                        .trim_start_matches("http://")
                                        .split('/')
                                        .next()
                                        .unwrap_or(&address)
                                        .chars()
                                        .take(13)
                                        .collect::<String>();
                                    if ui.small_button(format!("◉ {label}")).on_hover_text(&address).clicked() {
                                        self.address_input = address;
                                        self.navigate();
                                    }
                                }
                            });
                            ui.add_space(9.0);
                        }
                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(8.0);
                        let mut tab_to_close = None;
                        let mut close_others_in_workspace = None;
                        for pinned_section in [true, false] {
                            let query = self.tab_search.trim().to_lowercase();
                            let visible_indices = (0..self.tabs.len())
                                .filter(|index| {
                                    let tab = &self.tabs[*index];
                                    tab.workspace == self.active_workspace
                                        && tab.pinned == pinned_section
                                        && (query.is_empty()
                                            || tab.title.to_lowercase().contains(&query)
                                            || tab.address.to_lowercase().contains(&query))
                                })
                                .collect::<Vec<_>>();
                            if visible_indices.is_empty() {
                                continue;
                            }
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(if pinned_section { "ЗАКРЕПЛЁННЫЕ" } else { "ВКЛАДКИ" })
                                        .size(9.0)
                                        .strong()
                                        .color(egui::Color32::from_rgb(161, 172, 186)),
                                );
                                ui.label(
                                    egui::RichText::new(format!("{}", visible_indices.len()))
                                        .size(9.0)
                                        .color(egui::Color32::from_rgb(125, 137, 151)),
                                );
                            });
                            if pinned_section {
                                ui.horizontal_wrapped(|ui| {
                                    for index in visible_indices {
                                        let selected = index == self.active_tab;
                                        let title = self.tabs[index].title.clone();
                                        let address = self.tabs[index].address.clone();
                                        let glyph = title.chars().find(|ch| ch.is_alphanumeric()).unwrap_or('◉').to_uppercase().to_string();
                                        let response = ui.add_sized(
                                            [44.0, 40.0],
                                            egui::Button::new(
                                                egui::RichText::new(glyph)
                                                    .size(16.0)
                                                    .strong()
                                                    .color(if selected { egui::Color32::from_rgb(241, 244, 248) } else { egui::Color32::from_rgb(177, 181, 197) }),
                                            )
                                            .fill(if selected { egui::Color32::from_rgb(39, 70, 66) } else { egui::Color32::from_rgb(36, 38, 47) })
                                            .rounding(egui::Rounding::same(10.0)),
                                        ).on_hover_text(format!("{title}\n{address}"));
                                        if response.clicked() {
                                            self.active_tab = index;
                                            self.active_workspace = self.tabs[index].workspace;
                                            self.sync_address_from_tab();
                                            self.persist_session();
                                        }
                                        response.context_menu(|ui| {
                                            if ui.button("Открепить вкладку").clicked() {
                                                self.tabs[index].pinned = false;
                                                self.persist_session();
                                                ui.close_menu();
                                            }
                                            if ui.button("Закрыть вкладку").clicked() {
                                                tab_to_close = Some(index);
                                                ui.close_menu();
                                            }
                                            if ui.button("Закрыть другие вкладки").clicked() {
                                                close_others_in_workspace = Some(index);
                                                ui.close_menu();
                                            }
                                            ui.menu_button("Переместить в рабочее пространство", |ui| {
                                                let destinations = self.workspaces.clone();
                                                for (workspace_index, workspace_name) in destinations.iter().enumerate() {
                                                    if workspace_index != self.tabs[index].workspace && ui.button(workspace_name).clicked() {
                                                        self.tabs[index].workspace = workspace_index;
                                                        if index == self.active_tab { self.active_workspace = workspace_index; }
                                                        self.persist_session();
                                                        ui.close_menu();
                                                    }
                                                }
                                            });
                                        });
                                    }
                                });
                                ui.add_space(7.0);
                            } else {
                                for index in visible_indices {
                                    let selected = index == self.active_tab;
                                    let title = self.tabs[index].title.chars().take(24).collect::<String>();
                                    let address = self.tabs[index].address.clone();
                                    egui::Frame::default()
                                        .fill(if selected { egui::Color32::from_rgb(39, 70, 66) } else { egui::Color32::from_rgb(36, 38, 47) })
                                        .rounding(egui::Rounding::same(9.0))
                                        .inner_margin(egui::Margin::symmetric(9.0, 7.0))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new(if selected { "●" } else { "○" })
                                                        .size(9.0)
                                                        .color(if selected { egui::Color32::from_rgb(85, 197, 176) } else { egui::Color32::from_rgb(125, 130, 148) }),
                                                );
                                                let response = ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(&title)
                                                            .size(11.5)
                                                            .color(egui::Color32::from_rgb(241, 244, 248)),
                                                    )
                                                    .sense(egui::Sense::click_and_drag()),
                                                ).on_hover_text(format!("{title}\n{address}\nПеретащите, чтобы изменить порядок"));
                                                if response.clicked() {
                                                    self.active_tab = index;
                                                    self.active_workspace = self.tabs[index].workspace;
                                                    self.sync_address_from_tab();
                                                    self.persist_session();
                                                }
                                                if response.drag_started() {
                                                    self.tab_drag_source = Some(index);
                                                }
                                                if response.hovered() && ctx.input(|input| input.pointer.any_released()) {
                                                    if let Some(source) = self.tab_drag_source.take() {
                                                        self.move_tab(source, index);
                                                    }
                                                }
                                                response.context_menu(|ui| {
                                                    let pinned = self.tabs[index].pinned;
                                                    if ui.button(if pinned { "Открепить вкладку" } else { "Закрепить вкладку" }).clicked() {
                                                        self.tabs[index].pinned = !pinned;
                                                        self.persist_session();
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Закрыть другие вкладки").clicked() {
                                                        close_others_in_workspace = Some(index);
                                                        ui.close_menu();
                                                    }
                                                    ui.menu_button("Переместить в рабочее пространство", |ui| {
                                                        let destinations = self.workspaces.clone();
                                                        for (workspace_index, workspace_name) in destinations.iter().enumerate() {
                                                            if workspace_index != self.tabs[index].workspace && ui.button(workspace_name).clicked() {
                                                                self.tabs[index].workspace = workspace_index;
                                                                if index == self.active_tab {
                                                                    self.active_workspace = workspace_index;
                                                                }
                                                                self.persist_session();
                                                                ui.close_menu();
                                                            }
                                                        }
                                                    });
                                                });
                                                if selected || response.hovered() {
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        let pinned = self.tabs[index].pinned;
                                                        if ui.small_button(if pinned { "◆" } else { "◇" }).on_hover_text("Закрепить / открепить вкладку").clicked() {
                                                            self.tabs[index].pinned = !pinned;
                                                            self.persist_session();
                                                        }
                                                        if ui.small_button("×").on_hover_text("Закрыть вкладку").clicked() {
                                                            tab_to_close = Some(index);
                                                        }
                                                    });
                                                }
                                            });
                                        });
                                    ui.add_space(3.0);
                                }
                            }
                        }
                        if let Some(index) = close_others_in_workspace {
                            self.close_other_tabs_in_workspace(index);
                        }
                        if let Some(index) = tab_to_close {
                            self.close_tab(index);
                        }
                        ui.add_space(13.0);
                        ui.separator();
                        ui.add_space(5.0);
                        let bookmarks = self.bookmarks.clone();
                        ui.collapsing(format!("Закладки ({})", bookmarks.len()), |ui| {
                            let mut remove_bookmark = None;
                            if bookmarks.is_empty() {
                                ui.label(egui::RichText::new("Сохраняйте нужные страницы — они появятся здесь.")
                                    .size(11.0).color(egui::Color32::from_rgb(161, 172, 186)));
                            }
                            for address in bookmarks.iter().take(20) {
                                let label = address.trim_start_matches("https://")
                                    .trim_start_matches("http://")
                                    .chars().take(28).collect::<String>();
                                egui::Frame::default()
                                    .fill(egui::Color32::from_rgb(39, 46, 56))
                                    .rounding(egui::Rounding::same(8.0))
                                    .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(egui::RichText::new("☆")
                                                .color(egui::Color32::from_rgb(85, 197, 176)));
                                            let open = ui.add(
                                                egui::Label::new(egui::RichText::new(&label)
                                                    .size(10.5)
                                                    .color(egui::Color32::from_rgb(241, 244, 248)))
                                                    .sense(egui::Sense::click())
                                            ).on_hover_text(address);
                                            if open.clicked() {
                                                self.address_input = address.clone();
                                                self.navigate();
                                            }
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui.small_button("×").on_hover_text("Удалить закладку").clicked() {
                                                    remove_bookmark = Some(address.clone());
                                                }
                                            });
                                        });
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
                            if history.is_empty() {
                                ui.label(egui::RichText::new("Недавно посещённые страницы появятся здесь.")
                                    .size(11.0).color(egui::Color32::from_rgb(161, 172, 186)));
                            }
                            for address in history.iter().take(20) {
                                let label = address.chars().take(30).collect::<String>();
                                if ui.add_sized([ui.available_width(), 28.0], egui::Button::new(
                                    egui::RichText::new(format!("◷  {label}")).size(11.0)
                                ).fill(egui::Color32::from_rgb(39, 46, 56)).rounding(egui::Rounding::same(7.0))).on_hover_text(address).clicked() {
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
                                egui::Frame::default()
                                    .fill(egui::Color32::from_rgb(39, 46, 56))
                                    .rounding(egui::Rounding::same(8.0))
                                    .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(egui::RichText::new("↓").color(egui::Color32::from_rgb(85, 197, 176)));
                                            ui.vertical(|ui| {
                                                ui.label(egui::RichText::new(download.filename.chars().take(22).collect::<String>())
                                                    .size(10.5).strong().color(egui::Color32::from_rgb(241, 244, 248)))
                                                    .on_hover_text(&download.path);
                                                ui.label(egui::RichText::new(format_download_size(download.size))
                                                    .size(9.0).color(egui::Color32::from_rgb(161, 172, 186)));
                                            });
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui.small_button("↗").on_hover_text("Показать файл в папке").clicked() {
                                                    if let Err(error) = reveal_download(&download.path) {
                                                        self.status = error;
                                                    }
                                                }
                                            });
                                        });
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
                        ui.collapsing("Заметки", |ui| {
                            ui.label("Личные заметки хранятся локально в профиле браузера.");
                            ui.add(
                                egui::TextEdit::multiline(&mut self.notes)
                                    .hint_text("Ссылки, идеи и заметки…")
                                    .desired_rows(5)
                                    .desired_width(f32::INFINITY),
                            );
                            if ui.button("Сохранить заметки").clicked() {
                                if let Some(storage) = &self.storage {
                                    match storage.set_setting("notes", &self.notes) {
                                        Ok(()) => self.status = "Заметки сохранены локально.".to_owned(),
                                        Err(error) => self.status = format!("Не удалось сохранить заметки: {error}"),
                                    }
                                } else {
                                    self.status = "Локальное хранилище недоступно.".to_owned();
                                }
                            }
                        });
                        ui.add_space(12.0);
                        ui.collapsing("Быстрые инструменты", |ui| {
                            if ui.button("＋  Новая вкладка").clicked() {
                                self.new_tab();
                            }
                            if ui.button("⌂  На стартовую страницу").clicked() {
                                self.address_input = self.home_url.clone();
                                self.navigate();
                            }
                            if ui.button("⚙  Настройки браузера").clicked() {
                                self.settings_open = true;
                            }
                        });
                        ui.add_space(12.0);
                        egui::Frame::default()
                            .fill(egui::Color32::from_rgb(32, 37, 45))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgb(52, 61, 73),
                            ))
                            .rounding(egui::Rounding::same(12.0))
                            .inner_margin(egui::Margin::same(11.0))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("ДВИЖОК OBSCURA")
                                        .size(9.5)
                                        .strong()
                                        .color(egui::Color32::from_rgb(85, 197, 176)),
                                );
                                let engine_color = if self.engine_endpoint.is_some() {
                                    egui::Color32::from_rgb(166, 157, 224)
                                } else if self.engine_status == "Ошибка" {
                                    egui::Color32::from_rgb(232, 133, 139)
                                } else {
                                    egui::Color32::from_rgb(85, 197, 176)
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
                                            .color(egui::Color32::from_rgb(161, 172, 186)),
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
                                        .color(egui::Color32::from_rgb(161, 172, 186)),
                                );
                            });
                    });
                    }
            });
        }

        if let Some(rename_index) = self.workspace_rename {
            let mut open = true;
            let mut save = false;
            let mut cancel = false;
            egui::Window::new("Переименовать рабочее пространство")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.workspace_name_input).desired_width(240.0));
                    ui.horizontal(|ui| {
                        if ui.button("Сохранить").clicked() { save = true; }
                        if ui.button("Отмена").clicked() { cancel = true; }
                    });
                });
            if save {
                let name = self.workspace_name_input.trim().to_owned();
                if !name.is_empty() {
                    if let Some(workspace) = self.workspaces.get_mut(rename_index) { *workspace = name; }
                    if let Some(storage) = &self.storage { let _ = storage.set_setting("workspaces", &self.workspaces.join("\u{1f}")); }
                }
                self.workspace_rename = None;
            } else if !open || cancel {
                self.workspace_rename = None;
            }
        }

        if ctx.input(|input| input.pointer.any_released()) {
            self.tab_drag_source = None;
        }

        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                egui::Frame::default()
                    .fill(egui::Color32::from_rgb(23, 26, 32))
                    .inner_margin(egui::Margin::symmetric(13.0, 6.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let status_color = if self.engine_endpoint.is_some() {
                        egui::Color32::from_rgb(166, 157, 224)
                    } else {
                        egui::Color32::from_rgb(161, 172, 186)
                    };
                    ui.label(egui::RichText::new("●").size(9.0).color(status_color));
                    ui.label(
                        egui::RichText::new(&self.status)
                            .size(11.5)
                            .color(egui::Color32::from_rgb(241, 244, 248)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new("OBSCURA  •  LOCAL-FIRST BROWSER")
                                .size(9.0)
                                .strong()
                                .color(egui::Color32::from_rgb(161, 172, 186)),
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
                                        | egui::Key::K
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
                let canvas = ui.max_rect();
                let painter = ui.painter();
                let bg = egui::Color32::from_rgb(23, 26, 32);
                let surface = egui::Color32::from_rgb(32, 37, 45);
                let surface_hover = egui::Color32::from_rgb(39, 46, 56);
                let border = egui::Color32::from_rgb(52, 61, 73);
                let accent = egui::Color32::from_rgb(85, 197, 176);
                let text = egui::Color32::from_rgb(241, 244, 248);
                let muted = egui::Color32::from_rgb(161, 172, 186);
                painter.rect_filled(canvas, egui::Rounding::same(0.0), bg);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let content_width = ui.available_width().min(712.0);
                        ui.add_space((ui.available_height() * 0.11).clamp(36.0, 84.0));
                        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(content_width, ui.available_height()),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(10.0);
                                    ui.label(
                                        egui::RichText::new("A CALMER PLACE TO START")
                                            .size(11.0)
                                            .strong()
                                            .extra_letter_spacing(1.6)
                                            .color(accent),
                                    );
                                    ui.add_space(18.0);
                                    let mark_rect = ui.allocate_space(egui::vec2(64.0, 64.0)).1;
                                    ui.painter().circle_filled(mark_rect.center(), 30.0, egui::Color32::from_rgb(32, 37, 45));
                                    ui.painter().circle_stroke(mark_rect.center(), 30.0, egui::Stroke::new(1.0_f32, border));
                                    ui.painter().text(mark_rect.center(), egui::Align2::CENTER_CENTER, "◈", egui::FontId::proportional(27.0), accent);
                                    ui.add_space(12.0);
                                    ui.label(
                                        egui::RichText::new("A quieter way to browse.")
                                            .size(36.0)
                                            .strong()
                                            .color(text),
                                    );
                                    ui.add_space(5.0);
                                    ui.label(
                                        egui::RichText::new("A focused space for the things you do online.")
                                            .size(13.0)
                                            .color(muted),
                                    );
                                });

                                ui.add_space(36.0);
                                egui::Frame::default()
                                    .fill(egui::Color32::from_rgb(32, 37, 45))
                                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(52, 61, 73)))
                                    .rounding(egui::Rounding::same(14.0))
                                    .inner_margin(egui::Margin::symmetric(18.0, 3.0))
                                    .show(ui, |ui| {
                                        ui.set_min_height(54.0);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new("⌕")
                                                    .size(23.0)
                                                    .color(accent),
                                            );
                                            let search = ui.add(
                                                egui::TextEdit::singleline(&mut self.address_input)
                                                    .font(egui::FontId::new(14.0, egui::FontFamily::Monospace))
                                                    .hint_text("Search the web or enter an address")
                                                    .desired_width((ui.available_width() - 62.0).max(160.0))
                                                    .margin(egui::vec2(4.0, 10.0))
                                                    .frame(false),
                                            );
                                            if self.address_focus {
                                                search.request_focus();
                                                self.address_focus = false;
                                            }
                                            if search.lost_focus()
                                                && ui.input(|input| input.key_pressed(egui::Key::Enter))
                                            {
                                                self.navigate();
                                            }
                                            ui.add_space(6.0);
                                            ui.label(egui::RichText::new("CTRL  K").size(9.0).strong().color(muted));
                                            if ui.add_sized(
                                                [38.0, 36.0],
                                                egui::Button::new(
                                                    egui::RichText::new("→")
                                                        .size(21.0)
                                                        .strong()
                                                        .color(egui::Color32::from_rgb(28, 23, 22)),
                                                )
                                                .fill(accent)
                                                .rounding(egui::Rounding::same(10.0)),
                                            ).clicked() {
                                                self.navigate();
                                            }
                                        });
                                    });

                                ui.add_space(34.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("QUICK ACCESS")
                                            .size(10.0)
                                            .strong()
                                            .extra_letter_spacing(1.2)
                                            .color(accent),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.add(egui::Button::new(egui::RichText::new("EDIT").size(10.0).strong().color(muted)).fill(egui::Color32::TRANSPARENT).stroke(egui::Stroke::NONE)).clicked() {
                                            self.quick_access_edit_open = true;
                                        }
                                    });
                                });
                                ui.add_space(13.0);

                                let cards = [("GitHub", "Code & projects", "G", 0_usize), ("Figma", "Design workspace", "F", 1_usize), ("Documentation", "Reference library", "D", 2_usize), ("Reading list", "Saved for later", "R", 3_usize)];
                                let card_gap = 12.0;
                                let columns = if content_width < 700.0 { 2.0 } else { 4.0 };
                                let card_width = ((content_width - card_gap * (columns - 1.0)) / columns).clamp(150.0, 190.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(card_gap, card_gap);
                                    for (title, subtitle, letter, action) in cards {
                                        let (rect, response) = ui.allocate_exact_size(
                                            egui::vec2(card_width, 124.0),
                                            egui::Sense::click(),
                                        );
                                        let highlighted = response.hovered() || response.has_focus();
                                        let fill = if highlighted { surface_hover } else { surface };
                                        ui.painter().rect_filled(rect, egui::Rounding::same(13.0), fill);
                                        ui.painter().rect_stroke(
                                            rect,
                                            egui::Rounding::same(13.0),
                                            egui::Stroke::new(1.0_f32, if highlighted { accent } else { border }),
                                        );
                                        let icon_center = rect.left_top() + egui::vec2(31.0, 31.0);
                                        ui.painter().circle_filled(
                                            icon_center,
                                            16.0,
                                            if highlighted { egui::Color32::from_rgb(39, 70, 66) } else { egui::Color32::from_rgb(45, 53, 64) },
                                        );
                                        ui.painter().circle_stroke(
                                            icon_center,
                                            16.0,
                                            egui::Stroke::new(1.0_f32, if highlighted { accent } else { border }),
                                        );
                                        ui.painter().text(
                                            icon_center,
                                            egui::Align2::CENTER_CENTER,
                                            letter,
                                            egui::FontId::proportional(17.0),
                                            accent,
                                        );
                                        ui.painter().text(
                                            rect.right_bottom() - egui::vec2(15.0, 13.0),
                                            egui::Align2::RIGHT_BOTTOM,
                                            "↗",
                                            egui::FontId::proportional(13.0),
                                            if highlighted { accent } else { muted },
                                        );
                                        ui.painter().text(
                                            rect.left_bottom() + egui::vec2(16.0, -38.0),
                                            egui::Align2::LEFT_BOTTOM,
                                            title,
                                            egui::FontId::proportional(15.0),
                                            text,
                                        );
                                        ui.painter().text(
                                            rect.left_bottom() + egui::vec2(16.0, -17.0),
                                            egui::Align2::LEFT_BOTTOM,
                                            subtitle,
                                            egui::FontId::proportional(10.5),
                                            muted,
                                        );
                                        if response.clicked() {
                                            if action == 3 {
                                                // Reading list reuses the browser's saved-pages library.
                                                self.sidebar_open = true;
                                            } else {
                                                self.address_input = self.quick_access_urls[action].clone();
                                                self.navigate();
                                            }
                                        }
                                    }
                                });

                                let recent = self.history.iter().take(5).cloned().collect::<Vec<_>>();
                                ui.add_space(34.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("RECENTLY VISITED")
                                            .size(10.0)
                                            .strong()
                                            .extra_letter_spacing(1.1)
                                            .color(muted),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("VIEW HISTORY").clicked() {
                                            self.sidebar_open = true;
                                        }
                                    });
                                });
                                ui.add_space(10.0);
                                if recent.is_empty() {
                                    egui::Frame::default()
                                        .fill(surface)
                                        .stroke(egui::Stroke::new(1.0_f32, border))
                                        .rounding(egui::Rounding::same(12.0))
                                        .inner_margin(egui::Margin::symmetric(18.0, 20.0))
                                        .show(ui, |ui| {
                                            ui.label(egui::RichText::new("Your recent pages will appear here.")
                                                .size(12.0).color(muted));
                                        });
                                } else {
                                    ui.horizontal_wrapped(|ui| {
                                        for address in recent {
                                            let label = address
                                                .trim_start_matches("https://")
                                                .trim_start_matches("http://")
                                                .split('/')
                                                .next()
                                                .unwrap_or(&address);
                                            if ui.add(
                                                egui::Button::new(
                                                    egui::RichText::new(label).size(11.0).color(text),
                                                )
                                                .fill(surface)
                                                .stroke(egui::Stroke::new(1.0_f32, border))
                                                .rounding(egui::Rounding::same(8.0)),
                                            ).clicked() {
                                                self.address_input = address;
                                                self.navigate();
                                            }
                                        }
                                    });
                                }

                                ui.add_space(34.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("OBSCURA  /  PRIVACY")
                                            .size(9.0)
                                            .strong()
                                            .extra_letter_spacing(1.0)
                                            .color(muted),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new("Tracking protection is on")
                                            .size(10.0)
                                            .color(muted),
                                    );
                                });
                                },
                            );
                        });
                    });
            }
        });

        if self.quick_access_edit_open {
            let mut editor_open = self.quick_access_edit_open;
            let mut close_editor = false;
            egui::Window::new("Edit quick access").resizable(false).collapsible(false).default_width(460.0).open(&mut editor_open).show(ctx, |ui| {
                ui.label("Set the four destinations shown on your start page.");
                let labels = ["GitHub", "Figma", "Documentation", "Reading list"];
                for (index, label) in labels.iter().enumerate() {
                    ui.label(egui::RichText::new(*label).strong().size(11.0));
                    ui.add(egui::TextEdit::singleline(&mut self.quick_access_urls[index]).hint_text("https://example.com").desired_width(f32::INFINITY));
                }
                ui.horizontal(|ui| {
                    if ui.button("Save changes").clicked() {
                        let normalized = self.quick_access_urls.iter().map(|url| normalize_address(url, &self.search_provider)).collect::<Option<Vec<_>>>();
                        if let Some(urls) = normalized {
                            self.quick_access_urls = urls;
                            if let Some(storage) = &self.storage { let _ = storage.set_setting("quick_access_urls", &self.quick_access_urls.join("|")); }
                            close_editor = true;
                            self.status = "Quick access destinations saved.".to_owned();
                        } else { self.status = "Enter a valid address in all four fields.".to_owned(); }
                    }
                    if ui.button("Reset defaults").clicked() {
                        self.quick_access_urls = vec!["https://github.com".to_owned(), "https://www.figma.com".to_owned(), "https://developer.mozilla.org".to_owned(), "about:blank".to_owned()];
                    }
                });
            });
            self.quick_access_edit_open = editor_open && !close_editor;
        }

        if self.settings_open {
            let mut backup_feedback = None;
            let mut close_settings = false;
            let backup_inventory = self.storage.as_ref().map(Storage::list_backups);
            egui::Window::new("Настройки")
                .resizable(true)
                .collapsible(false)
                .default_width(520.0)
                .frame(
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(32, 37, 45))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(52, 61, 73),
                        ))
                        .rounding(egui::Rounding::same(16.0))
                        .inner_margin(egui::Margin::same(14.0)),
                )
                .open(&mut self.settings_open)
                .show(ctx, |ui| {
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(39, 46, 56))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(52, 61, 73),
                        ))
                        .rounding(egui::Rounding::same(12.0))
                        .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("OBSCURA  /  ПЕРСОНАЛИЗАЦИЯ")
                                    .size(10.0)
                                    .strong()
                                    .color(egui::Color32::from_rgb(85, 197, 176)),
                            );
                            ui.add_space(5.0);
                            ui.heading("Настрой своё пространство");
                            ui.label(
                                egui::RichText::new(
                                    "Домашняя страница и поиск — под твоим контролем.",
                                )
                                .size(12.0)
                                .color(egui::Color32::from_rgb(161, 172, 186)),
                            );
                        });
                    ui.add_space(12.0);
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(32, 37, 45))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(39, 46, 56),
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
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(32, 37, 45))
                        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(52, 61, 73)))
                        .rounding(egui::Rounding::same(13.0))
                        .inner_margin(egui::Margin::same(13.0))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("РАСПОЛОЖЕНИЕ И ИНТЕРФЕЙС")
                                .size(10.0).strong().color(egui::Color32::from_rgb(85, 197, 176)));
                            ui.add_space(3.0);
                            ui.label(egui::RichText::new("Выбери расположение панели и поведение компактного режима.")
                                .size(11.0).color(egui::Color32::from_rgb(161, 172, 186)));
                            ui.add_space(9.0);
                            if ui.checkbox(&mut self.sidebar_right, "Разместить боковую панель справа").changed() {
                        if let Some(storage) = &self.storage {
                            let _ = storage.set_setting("sidebar_right", if self.sidebar_right { "true" } else { "false" });
                        }
                    }
                            if ui.checkbox(&mut self.compact_hide_toolbar, "Скрывать панель инструментов в компактном режиме").changed() {
                                if let Some(storage) = &self.storage {
                                    let _ = storage.set_setting("compact_hide_toolbar", if self.compact_hide_toolbar { "true" } else { "false" });
                                }
                            }
                        });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Изменения применяются к текущему профилю браузера.")
                            .size(10.0).color(egui::Color32::from_rgb(125, 137, 151)));
                    });
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add_sized(
                                [132.0, 36.0],
                                egui::Button::new(
                                    egui::RichText::new("Сохранить настройки")
                                        .strong()
                                        .color(egui::Color32::from_rgb(23, 26, 32)),
                                )
                                .fill(egui::Color32::from_rgb(85, 197, 176))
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
                                    .fill(egui::Color32::from_rgb(36, 38, 47))
                                    .rounding(egui::Rounding::same(10.0)),
                            )
                            .clicked()
                        {
                            close_settings = true;
                        }
                    });
                    ui.add_space(12.0);
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(32, 37, 45))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(39, 46, 56),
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
                                                .color(egui::Color32::from_rgb(85, 197, 176)),
                                        );
                                    });
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new("Защита данных")
                                            .strong()
                                            .size(15.0)
                                            .color(egui::Color32::from_rgb(241, 244, 248)),
                                    );
                                    ui.label(
                                        egui::RichText::new("Резервные копии локальной базы")
                                            .size(11.5)
                                            .color(egui::Color32::from_rgb(161, 172, 186)),
                                    );
                                });
                            });
                            ui.add_space(7.0);
                            ui.label(
                                egui::RichText::new("Копия содержит закладки, историю, настройки и сессию. Профиль движка и загруженные файлы в неё не входят.")
                                    .size(11.5)
                                    .color(egui::Color32::from_rgb(161, 172, 186)),
                            );
                        });
                    ui.add_space(8.0);
                    if ui
                        .add_sized(
                            [220.0, 36.0],
                            egui::Button::new(
                                egui::RichText::new("＋  Создать резервную копию")
                                    .strong()
                                    .color(egui::Color32::from_rgb(23, 26, 32)),
                            )
                            .fill(egui::Color32::from_rgb(85, 197, 176))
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
                                    .fill(egui::Color32::from_rgb(32, 37, 45))
                                    .stroke(egui::Stroke::new(
                                        1.0_f32,
                                        egui::Color32::from_rgb(39, 46, 56),
                                    ))
                                    .rounding(egui::Rounding::same(11.0))
                                    .inner_margin(egui::Margin::same(11.0))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new(filename)
                                                .strong()
                                                .color(egui::Color32::from_rgb(241, 244, 248)),
                                        );
                                        ui.add_space(3.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{created} · {} · {verification}{checksum}",
                                                format_download_size(backup.size_bytes)
                                            ))
                                            .size(11.0)
                                            .color(egui::Color32::from_rgb(161, 172, 186)),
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
                        .fill(egui::Color32::from_rgb(32, 37, 45))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(52, 61, 73),
                        ))
                        .rounding(egui::Rounding::same(15.0))
                        .inner_margin(egui::Margin::same(16.0)),
                )
                .show(ctx, |ui| {
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(39, 46, 56))
                        .rounding(egui::Rounding::same(11.0))
                        .inner_margin(egui::Margin::same(12.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("ЗАМЕНА ЛОКАЛЬНОЙ БАЗЫ")
                                    .size(9.5)
                                    .strong()
                                    .color(egui::Color32::from_rgb(85, 197, 176)),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new("Текущая база браузера будет заменена выбранной резервной копией.")
                                    .strong()
                                    .color(egui::Color32::from_rgb(241, 244, 248)),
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
                                        .color(egui::Color32::from_rgb(23, 26, 32)),
                                )
                                .fill(egui::Color32::from_rgb(85, 197, 176))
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
                                    .fill(egui::Color32::from_rgb(36, 38, 47))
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
                                            title: if title.trim().is_empty() { address.clone() } else { title },
                                            address,
                                            workspace: self.active_workspace,
                                            pinned: false,
                                        })
                                    })
                                    .collect::<Vec<_>>();
                                if !restored_tabs.is_empty() {
                                    self.tabs = restored_tabs;
                                    self.active_workspace = self.tabs.first().map(|tab| tab.workspace).unwrap_or(0);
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