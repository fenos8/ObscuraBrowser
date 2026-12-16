use eframe::egui;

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
    status: String,
}

impl ObscuraApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.window_fill = egui::Color32::from_rgb(20, 22, 27);
        style.visuals.panel_fill = egui::Color32::from_rgb(20, 22, 27);
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        cc.egui_ctx.set_style(style);

        Self {
            tabs: vec![BrowserTab::new()],
            active_tab: 0,
            address_input: String::new(),
            bookmarks: Vec::new(),
            history: Vec::new(),
            status: "Интерфейс запущен. Подключение движка Obscura ещё не настроено.".to_owned(),
        }
    }

    fn navigate(&mut self) {
        let entered = self.address_input.trim();
        if entered.is_empty() {
            return;
        }

        let address = if entered.contains("://") {
            entered.to_owned()
        } else if entered.contains('.') && !entered.contains(' ') {
            format!("https://{entered}")
        } else {
            format!("https://www.google.com/search?q={}", entered.replace(' ', "+"))
        };

        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.address = address.clone();
            tab.title = address.clone();
        }
        self.address_input = address.clone();
        if self.history.last() != Some(&address) {
            self.history.push(address);
        }
        self.status = "Адрес принят. Рендеринг страницы будет доступен после подключения CDP.".to_owned();
    }

    fn new_tab(&mut self) {
        self.tabs.push(BrowserTab::new());
        self.active_tab = self.tabs.len() - 1;
        self.address_input.clear();
    }

    fn sync_address_from_tab(&mut self) {
        self.address_input = self.tabs
            .get(self.active_tab)
            .map(|tab| tab.address.clone())
            .unwrap_or_default();
    }
}

impl eframe::App for ObscuraApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("browser_chrome")
            .frame(egui::Frame::default().fill(egui::Color32::from_rgb(20, 22, 27)).inner_margin(egui::Margin::same(10)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let tab_count = self.tabs.len();
                    for index in 0..tab_count {
                        let title = self.tabs[index].title.chars().take(22).collect::<String>();
                        let selected = index == self.active_tab;
                        if ui.selectable_label(selected, format!("{}  ×", title)).clicked() {
                            self.active_tab = index;
                            self.sync_address_from_tab();
                        }
                    }
                    if ui.button("+").on_hover_text("Новая вкладка").clicked() {
                        self.new_tab();
                    }
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("←").on_hover_text("Назад").clicked() {
                        self.status = "История навигации будет подключена вместе с CDP.".to_owned();
                    }
                    if ui.button("→").on_hover_text("Вперёд").clicked() {
                        self.status = "Переход вперёд будет подключён вместе с CDP.".to_owned();
                    }
                    if ui.button("↻").on_hover_text("Обновить").clicked() {
                        self.status = "Обновление страницы требует активного CDP-сеанса.".to_owned();
                    }
                    let address = ui.add(
                        egui::TextEdit::singleline(&mut self.address_input)
                            .hint_text("Введите адрес сайта или поисковый запрос")
                            .desired_width(f32::INFINITY),
                    );
                    if address.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                        self.navigate();
                    }
                    if ui.button("Перейти").clicked() {
                        self.navigate();
                    }
                    if ui.button("☆").on_hover_text("Добавить закладку").clicked() {
                        if let Some(tab) = self.tabs.get(self.active_tab) {
                            if !tab.address.is_empty() && !self.bookmarks.contains(&tab.address) {
                                self.bookmarks.push(tab.address.clone());
                                self.status = "Добавлено в закладки.".to_owned();
                            }
                        }
                    }
                });
            });

        egui::SidePanel::left("sidebar")
            .resizable(true)
            .default_width(190.0)
            .width_range(145.0..=280.0)
            .show(ctx, |ui| {
                ui.heading("Obscura");
                ui.separator();
                ui.label("Библиотека");
                if ui.selectable_label(false, "Закладки").clicked() {
                    self.status = format!("Закладок: {}", self.bookmarks.len());
                }
                if ui.selectable_label(false, "История").clicked() {
                    self.status = format!("Записей истории: {}", self.history.len());
                }
                if ui.selectable_label(false, "Загрузки").clicked() {
                    self.status = "Менеджер загрузок ещё не реализован.".to_owned();
                }
                ui.separator();
                ui.label("Движок");
                ui.colored_label(egui::Color32::YELLOW, "Не подключён");
                ui.small("Obscura 0.2.9");
            });

        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small("ObscuraBrowser · ранняя разработка");
                });
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.25);
                ui.heading("ObscuraBrowser");
                ui.add_space(8.0);
                ui.label("Нативная оболочка для движка Obscura");
                ui.add_space(20.0);
                ui.label("Рабочая область страницы появится после подключения CDP и потока кадров.");
                ui.add_space(8.0);
                ui.colored_label(
                    egui::Color32::from_rgb(220, 180, 110),
                    "Это пока каркас интерфейса, а не готовый браузер.",
                );
                ui.add_space(18.0);
                if ui.button("Открыть новую вкладку").clicked() {
                    self.new_tab();
                }
            });
        });
    }
}
