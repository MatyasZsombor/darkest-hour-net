#![cfg_attr(windows, windows_subsystem = "windows")]
//! Darkest Hour Manager: one window to install the multiplayer fix, set the display
//! scaling and start the game. No settings of its own beyond remembered folders.
mod game;
#[cfg(not(windows))]
mod menu;
mod payload;
mod saves;
mod sys;
mod update;

use eframe::egui::{self, Color32, RichText};
use game::{Install, State};
use std::sync::mpsc::{channel, Receiver};

fn main() {
    if let Err(e) = run() {
        // A GUI app has no console: show the reason instead of silently exiting.
        rfd::MessageDialog::new()
            .set_title("Darkest Hour Manager")
            .set_description(format!("The window could not be opened:\n{e}"))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}

fn run() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Darkest Hour Manager")
            .with_app_id("dhmanager")
            .with_inner_size([600.0, 560.0])
            .with_min_inner_size([480.0, 420.0])
            .with_icon(std::sync::Arc::new(egui::IconData {
                rgba: include_bytes!("../assets/icon-64.rgba").to_vec(),
                width: 64,
                height: 64,
            })),
        ..Default::default()
    };
    eframe::run_native(
        "Darkest Hour Manager",
        opts,
        Box::new(|cc| {
            style(&cc.egui_ctx);
            Ok(Box::new(App::new(&cc.egui_ctx)))
        }),
    )
}

/// Slightly larger text than egui's defaults; readable hint lines.
fn style(ctx: &egui::Context) {
    use egui::{FontFamily::Proportional, FontId, TextStyle};
    ctx.all_styles_mut(|st| {
        st.text_styles = [
            (TextStyle::Heading, FontId::new(21.0, Proportional)),
            (TextStyle::Body, FontId::new(15.0, Proportional)),
            (TextStyle::Button, FontId::new(15.0, Proportional)),
            (TextStyle::Small, FontId::new(13.0, Proportional)),
            (TextStyle::Monospace, FontId::new(14.0, egui::FontFamily::Monospace)),
        ]
        .into();
        st.spacing.item_spacing = egui::vec2(8.0, 7.0);
        st.spacing.button_padding = egui::vec2(8.0, 4.0);
    });
}

struct App {
    installs: Vec<Install>,
    sel: usize,
    state: Option<State>,
    running: bool,
    tailscale: Option<String>,
    msg: Option<(bool, String)>, // (is_error, text)
    last_poll: f64,
    upd: Upd,
    /// The port text field, and why hosting on the saved port would fail (if it would).
    port_edit: String,
    port_problem: Option<String>,
    hosts_edit: String,
    /// Set after Play: reports if the launcher gave up.
    launch: Option<Receiver<String>>,
    saves: Vec<saves::Save>,
    /// Automatic save backup running in the background, and how the last one went.
    backup: Option<Receiver<Result<usize, String>>>,
    backup_error: Option<String>,
}

/// App self-update state.
enum Upd {
    Checking(Receiver<Result<Option<update::Release>, String>>),
    UpToDate,
    Failed(String),
    Available(update::Release),
    Installing(Receiver<Result<std::path::PathBuf, String>>, String),
}

/// Run `f` on a background thread; repaint when it is done.
fn background<T: Send + 'static>(ctx: &egui::Context, f: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(f());
        ctx.request_repaint();
    });
    rx
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        let mut a = App {
            installs: game::detect(),
            sel: 0,
            state: None,
            running: false,
            tailscale: sys::tailscale_ip(),
            msg: None,
            last_poll: 0.0,
            upd: Upd::Checking(background(ctx, update::check)),
            port_edit: String::new(),
            port_problem: None,
            hosts_edit: String::new(),
            launch: None,
            saves: Vec::new(),
            backup: None,
            backup_error: None,
        };
        a.refresh();
        a.start_backup(ctx);
        #[cfg(not(windows))]
        menu::refresh();
        // Restarted after an app update: bring the game files to the new version too.
        if std::env::args().any(|a| a == "--updated") {
            let outdated = a.state.as_ref().is_some_and(|s| s.netfix_outdated || s.scaling_outdated);
            a.msg = Some((false, format!("Updated to version {}.", env!("CARGO_PKG_VERSION"))));
            if outdated && !a.running {
                a.apply(game::update);
            }
        }
        a
    }

    fn current(&self) -> Option<&Install> {
        self.installs.get(self.sel)
    }

    fn refresh(&mut self) {
        self.state = self.current().map(game::read_state);
        self.saves = self.current().map(saves::list).unwrap_or_default();
        self.running = sys::game_running();
        self.port_edit = self.state.as_ref().map(|s| s.port.clone()).unwrap_or_default();
        self.hosts_edit = self.state.as_ref().map(|s| s.hosts.clone()).unwrap_or_default();
        self.check_port();
    }

    /// Back up changed saves in the background (never while the game may be writing one).
    fn start_backup(&mut self, ctx: &egui::Context) {
        if self.running || self.backup.is_some() {
            return;
        }
        if let Some(i) = self.current().cloned() {
            self.backup = Some(background(ctx, move || saves::backup(&i)));
        }
    }

    /// Only while the game is closed: when it runs, it may be the one using the port.
    fn check_port(&mut self) {
        self.port_problem = match &self.state {
            Some(s) if s.netfix && !self.running => s.port.parse().ok().and_then(sys::port_problem),
            _ => None,
        };
    }

    fn apply(&mut self, f: impl FnOnce(&Install) -> game::R) {
        let Some(i) = self.current().cloned() else { return };
        self.msg = Some(match f(&i) {
            Ok(m) => (false, m),
            Err(e) => (true, e),
        });
        self.refresh();
    }

    fn browse(&mut self) {
        let Some(dir) = rfd::FileDialog::new().set_title("Folder with Darkest Hour.exe").pick_folder() else {
            return;
        };
        match game::add_folder(dir) {
            Ok(i) => {
                self.installs = game::detect();
                self.sel = self.installs.iter().position(|o| o.dir == i.dir).unwrap_or(0);
                self.msg = None;
            }
            Err(e) => self.msg = Some((true, e)),
        }
        self.refresh();
    }

    /// Poll background jobs; show the "new version" line when there is one.
    fn update_section(&mut self, ui: &mut egui::Ui) {
        if let Upd::Checking(rx) = &self.upd {
            if let Ok(r) = rx.try_recv() {
                self.upd = match r {
                    Ok(Some(rel)) => Upd::Available(rel),
                    Ok(None) => Upd::UpToDate,
                    Err(e) => Upd::Failed(e),
                };
            }
        }
        if let Upd::Installing(rx, v) = &self.upd {
            match rx.try_recv() {
                Ok(Ok(exe)) => {
                    let e = update::restart(&exe);
                    self.msg = Some((true, format!("Updated to version {v}. Close the app and start it again ({e}).")));
                    self.upd = Upd::UpToDate;
                }
                Ok(Err(e)) => {
                    self.msg = Some((true, e));
                    self.upd = Upd::UpToDate;
                }
                Err(_) => {
                    ui.label(format!("Downloading version {v}..."));
                    ui.separator();
                }
            }
            return;
        }
        if let Upd::Available(rel) = &self.upd {
            let rel = rel.clone();
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(Color32::from_rgb(60, 140, 220), format!("Version {} is available.", rel.version));
                if ui.button("Update app").clicked() {
                    let r = rel.clone();
                    self.upd = Upd::Installing(background(ui.ctx(), move || update::install(&r)), rel.version.clone());
                }
                ui.hyperlink_to("What's new", &rel.page);
            });
            ui.separator();
        }
    }

    fn game_section(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Game");
            let names: Vec<String> = self.installs.iter().map(|i| i.label.clone()).collect();
            let mut sel = self.sel;
            egui::ComboBox::from_id_salt("game")
                .width(ui.available_width() - 90.0)
                .selected_text(names.get(sel).cloned().unwrap_or_else(|| "Not found".into()))
                .show_ui(ui, |ui| {
                    for (n, name) in names.iter().enumerate() {
                        ui.selectable_value(&mut sel, n, name);
                    }
                });
            if sel != self.sel {
                self.sel = sel;
                self.msg = None;
                self.refresh();
            }
            if ui.button("Browse...").clicked() {
                self.browse();
            }
        });
        if let (Some(i), Some(s)) = (self.current(), &self.state) {
            ui.label(RichText::new(i.dir.display().to_string()).small().weak());
            if s.supported {
                ui.label("Version: GOG 1.05.2 (supported)");
            } else {
                ui.colored_label(
                    Color32::from_rgb(200, 120, 40),
                    format!(
                        "This Darkest Hour.exe is not the supported GOG 1.05.2 version (sha256 {}...). Changes are disabled.",
                        &s.hash[..s.hash.len().min(12)]
                    ),
                );
            }
        } else {
            ui.label("Darkest Hour was not found. Use Browse to pick the folder that contains Darkest Hour.exe.");
        }
        if self.running {
            ui.colored_label(Color32::from_rgb(200, 120, 40), "The game is running. Close it to change settings.");
        }
        if self.state.as_ref().is_some_and(|s| s.supported && (s.netfix_outdated || s.scaling_outdated)) {
            ui.colored_label(
                Color32::from_rgb(200, 120, 40),
                "The installed files are a different version than this app's. All players should use the same version.",
            );
            if ui.add_enabled(!self.running, egui::Button::new("Update now")).clicked() {
                self.apply(game::update);
            }
        }
    }

    fn multiplayer_section(&mut self, ui: &mut egui::Ui, s: &State, editable: bool) {
        ui.heading("Multiplayer");
        let mut on = s.netfix;
        if ui.add_enabled(editable, egui::Checkbox::new(&mut on, "Multiplayer fix")).changed() {
            self.apply(|i| game::set_netfix(i, on));
        }
        ui.label(
            RichText::new(
                "Everyone in the game needs it. Host: Multiplayer > Internet > Host. \
                 Join: Multiplayer > Internet, type the host's IP, Join.",
            )
            .small()
            .weak(),
        );
        // What joining players type: the IP, plus :port when it is not the usual one.
        let suffix = if s.port == "2300" { String::new() } else { format!(":{}", s.port) };
        ui.horizontal(|ui| match &self.tailscale {
            Some(ip) => {
                let addr = format!("{ip}{suffix}");
                ui.label(format!("Your Tailscale address: {addr}"));
                if ui.small_button("Copy").clicked() {
                    ui.ctx().copy_text(addr.clone());
                    self.msg = Some((false, format!("Copied {addr}. Send it to the players who join you.")));
                }
            }
            None => {
                ui.label("Tailscale is not running (only needed to play over the internet).");
                if ui.small_button("Check again").clicked() {
                    self.tailscale = sys::tailscale_ip();
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Host port:");
            let field = ui.add_enabled(
                editable && s.netfix,
                egui::TextEdit::singleline(&mut self.port_edit).desired_width(64.0).char_limit(5),
            );
            let valid = self.port_edit.parse::<u16>().is_ok_and(|p| p >= 1024);
            let changed = self.port_edit != s.port;
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.add_enabled(editable && changed && valid, egui::Button::new("Save")).clicked() || (enter && changed && valid) {
                let p: u16 = self.port_edit.parse().unwrap();
                self.apply(|i| game::set_port(i, p));
            }
            if changed && !valid {
                ui.colored_label(Color32::from_rgb(220, 80, 60), "1024 to 65535");
            } else if s.port != "2300" && ui.add_enabled(editable, egui::Button::new("Use 2300")).clicked() {
                self.apply(|i| game::set_port(i, 2300));
            }
        });
        ui.label(
            RichText::new(format!(
                "Only the host needs this port open (TCP). Players who join type your IP{}.",
                if suffix.is_empty() { String::new() } else { format!(" followed by {suffix}") }
            ))
            .small()
            .weak(),
        );
        if let Some(p) = &self.port_problem {
            ui.colored_label(Color32::from_rgb(200, 120, 40), p);
        }
        egui::CollapsingHeader::new("Advanced").id_salt("advanced").show(ui, |ui| {
            let on = editable && s.netfix;
            ui.label("Extra hosts for the Local Area screen:");
            ui.horizontal(|ui| {
                let field = ui.add_enabled(
                    on,
                    egui::TextEdit::singleline(&mut self.hosts_edit).desired_width(260.0).hint_text("e.g. 100.64.1.2, 100.64.1.3"),
                );
                let changed = self.hosts_edit != s.hosts;
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.add_enabled(on && changed, egui::Button::new("Save")).clicked() || (on && changed && enter) {
                    let h = self.hosts_edit.clone();
                    self.apply(|i| game::set_hosts(i, &h));
                }
            });
            ui.label(
                RichText::new("Friends' IPs, separated by commas. Only for Local Area; the Internet screen does not need it.")
                    .small()
                    .weak(),
            );
            let (mut log, mut detailed) = (s.log, s.trace);
            ui.horizontal(|ui| {
                let a = ui.add_enabled(on, egui::Checkbox::new(&mut log, "Write a log file (dhnet.log)")).changed();
                let b = ui.add_enabled(on && log, egui::Checkbox::new(&mut detailed, "Detailed, for bug reports")).changed();
                if a || b {
                    self.apply(|i| game::set_logging(i, log, detailed));
                }
            });
        });
    }

    /// This app: version, update status, Linux app menu entry.
    fn app_section(&mut self, ui: &mut egui::Ui) {
        ui.heading("App");
        let status = match &self.upd {
            Upd::Checking(_) => " (checking for updates...)".to_string(),
            Upd::UpToDate => " (up to date)".to_string(),
            Upd::Failed(_) => " (could not check for updates)".to_string(),
            _ => String::new(),
        };
        let label = ui.label(format!("Darkest Hour Manager {}{status}", env!("CARGO_PKG_VERSION")));
        if let Upd::Failed(e) = &self.upd {
            label.on_hover_text(e);
        }
        #[cfg(not(windows))]
        ui.horizontal(|ui| {
            if menu::installed() {
                ui.label("In the app menu.");
                if ui.small_button("Remove from app menu").clicked() {
                    self.msg = Some(match menu::remove() { Ok(m) => (false, m), Err(e) => (true, e) });
                }
            } else if ui.button("Add to app menu").clicked() {
                self.msg = Some(match menu::add() { Ok(m) => (false, m), Err(e) => (true, e) });
            }
        });
        ui.hyperlink_to("Help and source code", format!("https://github.com/{}", update::REPO));
    }

    fn display_section(&mut self, ui: &mut egui::Ui, s: &State, editable: bool) {
        ui.heading("Display");
        let res = s.res.map_or("unknown".to_string(), |(w, h)| format!("{w} x {h}"));
        let orig = s.orig.map_or("unknown resolution".to_string(), |((w, h), full)| {
            format!("{w} x {h}, {}", if full { "fullscreen" } else { "window" })
        });
        let current = if s.scaling { (s.res, true) } else { (None, false) };
        ui.add_enabled_ui(editable, |ui| {
            let mut choice = current;
            ui.radio_value(&mut choice, (None, false), format!("Original: {orig}, no scaling"));
            for (w, h, label) in game::SIZES {
                ui.radio_value(&mut choice, (Some((w, h)), true), label);
            }
            if s.scaling && !game::SIZES.iter().any(|(w, h, _)| s.res == Some((*w, *h))) {
                ui.label(format!("Currently scaled from {res}."));
            }
            if choice != current {
                self.apply(|i| game::set_display(i, choice.0));
            }
            if s.scaling {
                ui.horizontal(|ui| {
                    let mut window = s.window;
                    ui.radio_value(&mut window, false, "Fullscreen");
                    ui.radio_value(&mut window, true, "Window");
                    if window != s.window {
                        self.apply(|i| game::set_window(i, window));
                    }
                });
                ui.label(RichText::new("Alt+Enter switches while playing.").small().weak());
            }
        });
    }
}

impl App {
    fn saves_section(&mut self, ui: &mut egui::Ui) {
        ui.heading("Saves");
        let Some(i) = self.current().cloned() else { return };
        if self.saves.is_empty() {
            ui.label("No saved games yet. In the game: F10 (Game Management) > Save.");
        } else {
            egui::Grid::new("saves").num_columns(4).spacing([16.0, 4.0]).striped(true).show(ui, |ui| {
                for s in &self.saves {
                    ui.label(&s.name);
                    ui.label(s.date.as_deref().unwrap_or(""));
                    ui.label(saves::ago(s.modified));
                    ui.label(RichText::new(saves::size(s.size)).weak());
                    ui.end_row();
                }
            });
        }
        ui.label(
            RichText::new(format!(
                "Backed up automatically when the app starts, when the game closes and before Play: the last {} versions of each save.",
                saves::KEEP
            ))
            .small()
            .weak(),
        );
        if let Some(e) = &self.backup_error {
            ui.colored_label(Color32::from_rgb(220, 80, 60), e);
        }
        ui.horizontal(|ui| {
            let dir = saves::dir(&i);
            if ui.add_enabled(dir.is_dir(), egui::Button::new("Open saves folder")).clicked() {
                let _ = sys::open(&dir);
            }
            let backups = saves::backup_dir(&i);
            let have = backups.as_ref().is_some_and(|b| b.is_dir());
            if ui.add_enabled(have, egui::Button::new("Open backups folder")).clicked() {
                let _ = sys::open(backups.as_ref().unwrap());
            }
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Notice the game starting/stopping (cheap; every 2 s).
        let now = ctx.input(|i| i.time);
        if now - self.last_poll > 2.0 {
            self.last_poll = now;
            let running = sys::game_running();
            if running != self.running {
                self.refresh();
                // The game just closed: back up what was saved during the session.
                self.start_backup(ctx);
            } else {
                self.check_port();
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
        if let Some(rx) = &self.backup {
            if let Ok(r) = rx.try_recv() {
                self.backup_error = r.err();
                self.backup = None;
            }
        }
        if let Some(rx) = &self.launch {
            match rx.try_recv() {
                Ok(e) => {
                    self.msg = Some((true, e));
                    self.launch = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.launch = None,
                Err(_) => {}
            }
        }

        egui::TopBottomPanel::bottom("actions").show(ctx, |ui| {
            ui.add_space(6.0);
            if let Some((err, text)) = &self.msg {
                let color = if *err { Color32::from_rgb(220, 80, 60) } else { ui.visuals().text_color() };
                ui.colored_label(color, text);
                ui.add_space(4.0);
            }
            ui.horizontal(|ui| {
                let have = self.current().is_some();
                let play = egui::Button::new(RichText::new("  Play  ").heading());
                if ui.add_enabled(have && !self.running, play).clicked() {
                    if let Some(i) = self.current().cloned() {
                        // Before the game can overwrite a save with the host's version.
                        // Usually nothing to copy: closing the game already backed up.
                        self.backup_error = saves::backup(&i).err();
                        match game::play_watched(&i) {
                            Ok(rx) => {
                                self.launch = Some(rx);
                                self.msg = Some((false, "Starting Darkest Hour...".into()));
                            }
                            Err(e) => self.msg = Some((true, e)),
                        }
                    }
                }
                if ui.add_enabled(have, egui::Button::new("Open game folder")).clicked() {
                    if let Some(i) = self.current() {
                        let _ = sys::open(&i.dir);
                    }
                }
                let log = self.current().map(|i| i.dir.join("dhnet.log"));
                if ui.add_enabled(log.as_ref().is_some_and(|l| l.is_file()), egui::Button::new("Open log")).clicked() {
                    let _ = sys::open(log.as_ref().unwrap());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can = have && !self.running && self.state.as_ref().is_some_and(|s| s.netfix || s.scaling);
                    if ui.add_enabled(can, egui::Button::new("Remove all")).clicked() {
                        self.apply(game::uninstall);
                    }
                });
            });
            ui.add_space(6.0);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                self.update_section(ui);
                self.game_section(ui);
                if let Some(s) = self.state.clone() {
                    let editable = s.supported && !self.running;
                    ui.separator();
                    self.multiplayer_section(ui, &s, editable);
                    ui.separator();
                    self.display_section(ui, &s, editable);
                    ui.separator();
                    self.saves_section(ui);
                }
                ui.separator();
                self.app_section(ui);
            });
        });
    }
}
