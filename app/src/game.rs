//! Finding Darkest Hour installs, reading their state, and changing it.
//! Same file layout and backups as dist-src/install.sh, so both can be mixed.
use crate::{payload, sys};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const SUPPORTED_SHA256: &str = "7a1ae8bb802377b6c9ec808f420ace58475d1816464390422cf97ad450a51eb4";
const EXE: &str = "Darkest Hour.exe";
const MANIFEST: &str = "Darkest Hour.exe.manifest";
const CFG_BAK: &str = "settings.cfg.dhnet-bak";
const REG_KEY: &str = r"[Software\\Wine\\AppDefaults\\Darkest Hour.exe\\DllOverrides]";

/// Display sizes offered in the app: (width, height, label).
pub const SIZES: [(u32, u32, &str); 2] = [
    (1366, 768, "1366 x 768, scaled to full screen (everything 1.4x larger)"),
    (1600, 900, "1600 x 900, scaled to full screen (1.2x larger, more map)"),
];

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(windows, allow(dead_code))]
pub enum Launch {
    /// Lutris game, started with `lutris <uri>` (lutris:rungameid/<id>, or rungame/<slug>).
    Lutris(String),
    /// Wine prefix without Lutris: `wine "Darkest Hour.exe"`.
    Wine,
    /// Windows: start the exe directly.
    Native,
}

#[derive(Clone, Debug)]
pub struct Install {
    pub dir: PathBuf,
    pub prefix: Option<PathBuf>,
    pub launch: Launch,
    pub label: String,
}

impl Install {
    fn new(dir: PathBuf, launch: Launch, label: String) -> Self {
        let prefix = dir
            .ancestors()
            .find(|a| a.file_name().is_some_and(|n| n == "drive_c"))
            .and_then(|d| d.parent())
            .map(Path::to_path_buf);
        Install { dir, prefix, launch, label }
    }
    fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
}

fn is_game_dir(d: &Path) -> bool {
    d.join(EXE).is_file()
}

// ---------- detection ----------

/// All installs found on this machine, plus folders the user picked earlier.
pub fn detect() -> Vec<Install> {
    let mut v = Vec::new();
    #[cfg(not(windows))]
    detect_linux(&mut v);
    #[cfg(windows)]
    detect_windows(&mut v);
    for dir in saved_folders() {
        add(&mut v, Install::new(dir.clone(), default_launch(&dir), format!("{}", dir.display())));
    }
    v
}

fn add(v: &mut Vec<Install>, i: Install) {
    let canon = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if is_game_dir(&i.dir) && !v.iter().any(|o| canon(&o.dir) == canon(&i.dir)) {
        v.push(i);
    }
}

pub fn default_launch(dir: &Path) -> Launch {
    if cfg!(windows) {
        Launch::Native
    } else if dir.components().any(|c| c.as_os_str() == "drive_c") {
        Launch::Wine
    } else {
        Launch::Native
    }
}

/// Lutris library id of the game whose config file is games/<stem>.yml.
#[cfg(not(windows))]
fn lutris_id(home: &Path, stem: &str) -> Option<i64> {
    use rusqlite::{Connection, OpenFlags};
    let db = Connection::open_with_flags(home.join(".local/share/lutris/pga.db"), OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.query_row("SELECT id FROM games WHERE configpath = ?1 AND installed = 1", [stem], |r| r.get(0)).ok()
}

#[cfg(not(windows))]
fn detect_linux(v: &mut Vec<Install>) {
    let Some(home) = dirs::home_dir() else { return };
    // Lutris: games/*.yml with `exe:` and `prefix:` under `game:`, `slug:` at top level.
    for dir in [home.join(".local/share/lutris/games"), home.join(".config/lutris/games")] {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(text) = fs::read_to_string(e.path()) else { continue };
            let field = |indent: &str, key: &str| {
                text.lines()
                    .find_map(|l| l.strip_prefix(indent)?.strip_prefix(key)?.strip_prefix(':'))
                    .map(|s| s.trim().trim_matches(['\'', '"']).to_string())
            };
            let (Some(exe), Some(slug)) = (field("  ", "exe"), field("", "slug")) else { continue };
            let prefix = field("  ", "prefix").map(PathBuf::from);
            let exe = PathBuf::from(&exe);
            let exe = if exe.is_absolute() { exe } else { prefix.clone().unwrap_or_default().join(exe) };
            let Some(gdir) = exe.parent() else { continue };
            let name = field("", "name").unwrap_or_else(|| slug.clone());
            // The yml's slug can differ from the library's; the library id is reliable.
            let uri = e
                .path()
                .file_stem()
                .and_then(|s| lutris_id(&home, &s.to_string_lossy()))
                .map_or_else(|| format!("lutris:rungame/{slug}"), |id| format!("lutris:rungameid/{id}"));
            add(v, Install::new(gdir.to_path_buf(), Launch::Lutris(uri), format!("Lutris: {name}")));
        }
    }
    // Plain Wine prefixes in the usual places.
    for base in [home.join("Games"), home.join(".wine")] {
        for p in glob_game_dirs(&base) {
            let label = format!("Wine: {}", p.display());
            add(v, Install::new(p, Launch::Wine, label));
        }
    }
}

/// <base>[/*[/*]]/drive_c/GOG Games/Darkest Hour (and Program Files variants).
#[cfg(not(windows))]
fn glob_game_dirs(base: &Path) -> Vec<PathBuf> {
    let subs = |d: &Path| -> Vec<PathBuf> {
        fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()
    };
    let mut prefixes = vec![base.to_path_buf()];
    for a in subs(base) {
        prefixes.extend(subs(&a));
        prefixes.push(a);
    }
    let rel = ["drive_c/GOG Games/Darkest Hour", "drive_c/Program Files (x86)/GOG Galaxy/Games/Darkest Hour"];
    prefixes.iter().flat_map(|p| rel.iter().map(move |r| p.join(r))).filter(|p| is_game_dir(p)).collect()
}

#[cfg(windows)]
fn detect_windows(v: &mut Vec<Install>) {
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    for key in [r"SOFTWARE\WOW6432Node\GOG.com\Games\1445505773", r"SOFTWARE\GOG.com\Games\1445505773"] {
        if let Ok(path) = hklm.open_subkey(key).and_then(|k| k.get_value::<String, _>("path")) {
            add(v, Install::new(PathBuf::from(path), Launch::Native, "GOG".into()));
        }
    }
    for p in [
        r"C:\GOG Games\Darkest Hour",
        r"C:\Program Files (x86)\GOG Galaxy\Games\Darkest Hour",
        r"C:\Program Files (x86)\Steam\steamapps\common\Darkest Hour",
    ] {
        add(v, Install::new(PathBuf::from(p), Launch::Native, p.into()));
    }
}

// ---------- remembered folders ----------

fn folders_file() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("dhmanager").join("folders.txt"))
}

fn saved_folders() -> Vec<PathBuf> {
    folders_file()
        .and_then(|f| fs::read_to_string(f).ok())
        .map(|s| s.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect())
        .unwrap_or_default()
}

/// Remember a folder the user picked. Returns the install, or an error text.
pub fn add_folder(dir: PathBuf) -> Result<Install, String> {
    if !is_game_dir(&dir) {
        return Err(format!("No \"{EXE}\" in {}", dir.display()));
    }
    let mut list = saved_folders();
    if !list.contains(&dir) {
        list.push(dir.clone());
        if let Some(f) = folders_file() {
            let _ = fs::create_dir_all(f.parent().unwrap());
            let text: String = list.iter().map(|p| format!("{}\n", p.display())).collect();
            fs::write(f, text).map_err(|e| format!("Could not save the folder list: {e}"))?;
        }
    }
    let label = format!("{}", dir.display());
    Ok(Install::new(dir.clone(), default_launch(&dir), label))
}

// ---------- state ----------

#[derive(Clone, Debug, Default)]
pub struct State {
    pub supported: bool,
    pub hash: String,
    pub netfix: bool,
    /// Installed files differ from the ones in this app (older or newer version).
    pub netfix_outdated: bool,
    pub scaling: bool,
    pub scaling_outdated: bool,
    /// Resolution the game renders at (from settings.cfg), None = unreadable.
    pub res: Option<(u32, u32)>,
    pub game_fullscreen: bool,
    /// What "Original" restores: the resolution/mode from the settings.cfg backup (or the current one).
    pub orig: Option<((u32, u32), bool)>,
    /// cnc-ddraw shows a window instead of fullscreen.
    pub window: bool,
    pub port: String,
    /// dhnet.ini: extra hosts for the Local Area screen, log on/off, detailed log.
    pub hosts: String,
    pub log: bool,
    pub trace: bool,
}

fn sha256(path: &Path) -> std::io::Result<String> {
    let data = fs::read(path)?;
    Ok(Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect())
}

/// Lines 4-7 of settings.cfg: resolution choice, width, height, display mode.
fn cfg_values(text: &str) -> Vec<String> {
    text.lines()
        .skip(3)
        .take(4)
        .map(|l| l.split([' ', '#', '\r']).next().unwrap_or("").to_string())
        .collect()
}

/// (resolution, fullscreen) from settings.cfg text.
fn cfg_display(text: &str) -> Option<((u32, u32), bool)> {
    let v = cfg_values(text);
    if v.len() != 4 {
        return None;
    }
    let res = match v[0].as_str() {
        "0" => Some((1024, 768)),
        "1" => Some((1152, 864)),
        "2" => Some((1280, 768)),
        "3" => Some((1280, 1024)),
        "4" => Some((1440, 900)),
        "5" => Some((1600, 1024)),
        _ => v[1].parse().ok().zip(v[2].parse().ok()),
    }?;
    Some((res, v[3] == "0"))
}

fn ini_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim().eq_ignore_ascii_case(key)).then(|| v.trim().to_string())
    })
}

pub fn read_state(i: &Install) -> State {
    let hash = sha256(&i.file(EXE)).unwrap_or_default();
    let mut s = State {
        supported: hash == SUPPORTED_SHA256,
        hash,
        netfix: i.file("dhnet.dll").is_file() && i.file(MANIFEST).is_file(),
        scaling: i.file("ddraw.dll").is_file() && i.file("ddraw.ini").is_file(),
        port: "2300".into(),
        ..Default::default()
    };
    let differs = |name: &str, want: &[u8]| fs::read(i.file(name)).is_ok_and(|have| have != want);
    s.netfix_outdated = s.netfix && (differs("dhnet.dll", payload::DHNET_DLL) || differs(MANIFEST, payload::MANIFEST));
    s.scaling_outdated = s.scaling && differs("ddraw.dll", payload::DDRAW_DLL);
    let cur = fs::read_to_string(i.file("settings.cfg")).ok().and_then(|t| cfg_display(&t));
    if let Some((res, fs_)) = cur {
        s.res = Some(res);
        s.game_fullscreen = fs_;
    }
    s.orig = fs::read_to_string(i.file(CFG_BAK)).ok().and_then(|t| cfg_display(&t)).or(cur);
    if let Ok(t) = fs::read_to_string(i.file("ddraw.ini")) {
        s.window = ini_value(&t, "windowed").is_some_and(|v| v == "true")
            && ini_value(&t, "fullscreen").is_none_or(|v| v != "true");
    }
    s.log = true;
    if let Ok(t) = fs::read_to_string(i.file("dhnet.ini")) {
        if let Some(p) = ini_value(&t, "port").filter(|p| !p.is_empty()) {
            s.port = p;
        }
        s.hosts = ini_value(&t, "hosts").unwrap_or_default();
        s.log = ini_value(&t, "log").is_none_or(|v| !v.eq_ignore_ascii_case("off"));
        s.trace = ini_value(&t, "trace").is_some_and(|v| v != "0" && !v.is_empty());
    }
    s
}

// ---------- changes ----------

pub type R = Result<String, String>;

fn io<T>(what: &str, r: std::io::Result<T>) -> Result<T, String> {
    r.map_err(|e| format!("{what}: {e}"))
}

/// Refuse changes while the game (or its Wine prefix) is running.
pub fn check_not_running(i: &Install) -> Result<(), String> {
    if sys::game_running() {
        return Err("Darkest Hour is running. Close it first.".into());
    }
    if let Some(p) = &i.prefix {
        if sys::wineserver_running(p) {
            return Err("Wine is still running for this game. Wait a few seconds and try again.".into());
        }
    }
    Ok(())
}

fn remove(p: PathBuf) -> Result<(), String> {
    match fs::remove_file(&p) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Remove {}: {e}", p.display())),
        _ => Ok(()),
    }
}

pub fn set_netfix(i: &Install, on: bool) -> R {
    check_not_running(i)?;
    if !on {
        remove(i.file("dhnet.dll"))?;
        remove(i.file(MANIFEST))?;
        return Ok("Multiplayer fix removed (dhnet.ini kept).".into());
    }
    if sha256(&i.file(EXE)).unwrap_or_default() != SUPPORTED_SHA256 {
        return Err("This Darkest Hour.exe is not the supported GOG 1.05.2 version.".into());
    }
    io("Write dhnet.dll", fs::write(i.file("dhnet.dll"), payload::DHNET_DLL))?;
    io("Write manifest", fs::write(i.file(MANIFEST), payload::MANIFEST))?;
    if !i.file("dhnet.ini").exists() {
        io("Write dhnet.ini", fs::write(i.file("dhnet.ini"), payload::DHNET_INI))?;
    }
    // Windows caches "no external manifest" per exe timestamp: touch the exe so it is re-read.
    #[cfg(windows)]
    if let Ok(f) = fs::File::options().write(true).open(i.file(EXE)) {
        let _ = f.set_modified(std::time::SystemTime::now());
    }
    Ok("Multiplayer fix installed.".into())
}

/// Rewrite settings.cfg lines 4-7, keeping comments and CRLF line ends.
fn set_cfg(i: &Install, vals: &[String]) -> Result<(), String> {
    let path = i.file("settings.cfg");
    let text = io("Read settings.cfg", fs::read_to_string(&path))?;
    let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
    for (n, v) in vals.iter().enumerate() {
        if let Some(l) = lines.get_mut(3 + n) {
            let rest = l.find([' ', '#', '\r']).map(|k| l[k..].to_string()).unwrap_or_default();
            *l = format!("{v}{rest}");
        }
    }
    io("Write settings.cfg", fs::write(&path, lines.join("\n")))
}

/// Per-exe DLL override in the prefix so Wine uses the game folder's ddraw.dll.
fn wine_override(i: &Install, on: bool) -> Result<(), String> {
    let Some(prefix) = &i.prefix else { return Ok(()) };
    let reg = prefix.join("user.reg");
    let Ok(text) = fs::read_to_string(&reg) else { return Ok(()) };
    let bak = prefix.join("user.reg.dhnet-bak");
    if !bak.exists() {
        io("Back up user.reg", fs::copy(&reg, &bak))?;
    }
    let mut out = String::with_capacity(text.len() + 128);
    let mut skip = false;
    for l in text.split_inclusive('\n') {
        if l.starts_with(REG_KEY) {
            skip = true;
            continue;
        }
        if skip && l.starts_with('[') {
            skip = false;
        }
        if !skip {
            out.push_str(l);
        }
    }
    if on {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        out.push_str(&format!("\n{REG_KEY} {now}\n\"ddraw\"=\"native,builtin\"\n"));
    }
    let tmp = prefix.join("user.reg.tmp");
    io("Write user.reg", fs::write(&tmp, out))?;
    io("Write user.reg", fs::rename(&tmp, &reg))
}

/// None = original display (scaling off, old resolution restored), Some = render at WxH and scale.
pub fn set_display(i: &Install, size: Option<(u32, u32)>) -> R {
    check_not_running(i)?;
    let bak = i.file(CFG_BAK);
    match size {
        None => {
            remove(i.file("ddraw.dll"))?;
            remove(i.file("ddraw.ini"))?;
            wine_override(i, false)?;
            if let Ok(t) = fs::read_to_string(&bak) {
                set_cfg(i, &cfg_values(&t))?;
                remove(bak)?;
            }
            Ok("Display scaling removed, previous resolution restored.".into())
        }
        Some((w, h)) => {
            if !bak.exists() {
                io("Back up settings.cfg", fs::copy(i.file("settings.cfg"), &bak))?;
            }
            io("Write ddraw.dll", fs::write(i.file("ddraw.dll"), payload::DDRAW_DLL))?;
            if !i.file("ddraw.ini").exists() {
                io("Write ddraw.ini", fs::write(i.file("ddraw.ini"), payload::DDRAW_INI))?;
            }
            set_cfg(i, &["6".into(), w.to_string(), h.to_string(), "0".into()])?;
            wine_override(i, true)?;
            Ok(format!("The game now renders at {w} x {h} and is scaled to your screen."))
        }
    }
}

/// The port the host listens on (dhnet.ini `port=`). Comments and other keys are kept.
/// Set one key in dhnet.ini (created from the default if missing). Comments and other keys are kept.
fn set_ini(i: &Install, key: &str, value: &str) -> Result<(), String> {
    check_not_running(i)?;
    let path = i.file("dhnet.ini");
    let text = fs::read_to_string(&path).unwrap_or_else(|_| String::from_utf8_lossy(payload::DHNET_INI).into_owned());
    let crlf = text.contains("\r\n");
    let mut found = false;
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| {
            if !found && l.split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key)) {
                found = true;
                format!("{key}={value}")
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        if !lines.iter().any(|l| l.trim().eq_ignore_ascii_case("[dhnet]")) {
            lines.push("[dhnet]".into());
        }
        let at = lines.iter().position(|l| l.trim().eq_ignore_ascii_case("[dhnet]")).unwrap() + 1;
        lines.insert(at, format!("{key}={value}"));
    }
    let nl = if crlf { "\r\n" } else { "\n" };
    io("Write dhnet.ini", fs::write(&path, lines.join(nl) + nl))
}

/// The port the host listens on.
pub fn set_port(i: &Install, port: u16) -> R {
    if port < 1024 {
        return Err("Choose a port from 1024 to 65535.".into());
    }
    set_ini(i, "port", &port.to_string())?;
    Ok(if port == 2300 {
        "Hosting on the usual port 2300.".to_string()
    } else {
        format!("Hosting on port {port}. Players who join type your IP followed by :{port}.")
    })
}

/// Extra addresses the Local Area screen asks for games (comma separated IPs or IP:port).
pub fn set_hosts(i: &Install, hosts: &str) -> R {
    let list: Vec<&str> = hosts.split([',', ' ', ';']).map(str::trim).filter(|h| !h.is_empty()).collect();
    if let Some(bad) = list.iter().find(|h| !h.chars().all(|c| c.is_ascii_alphanumeric() || ".:-".contains(c))) {
        return Err(format!("\"{bad}\" is not an address. Use IPs like 100.64.1.2, separated by commas."));
    }
    set_ini(i, "hosts", &list.join(","))?;
    Ok(if list.is_empty() { "No extra hosts.".into() } else { format!("Local Area also looks at: {}.", list.join(", ")) })
}

/// Log file on/off, and the detailed log (every message) for bug reports.
pub fn set_logging(i: &Install, log: bool, detailed: bool) -> R {
    set_ini(i, "log", if log { "" } else { "off" })?;
    set_ini(i, "trace", if log && detailed { "1" } else { "0" })?;
    Ok(match (log, detailed) {
        (false, _) => "No log file.".into(),
        (true, false) => "The log is written to dhnet.log in the game folder.".into(),
        (true, true) => "Detailed log on: dhnet.log gets large. Turn it off after sending it.".into(),
    })
}

/// Fullscreen (scaled) or a resizable window; only with scaling on.
pub fn set_window(i: &Install, window: bool) -> R {
    check_not_running(i)?;
    let path = i.file("ddraw.ini");
    let text = io("Read ddraw.ini", fs::read_to_string(&path))?;
    let want = [("fullscreen", !window), ("windowed", window)];
    let mut seen = [false; 2];
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| {
            for (n, (k, v)) in want.iter().enumerate() {
                if l.split_once('=').is_some_and(|(lk, _)| lk.trim().eq_ignore_ascii_case(k)) {
                    seen[n] = true;
                    return format!("{k}={v}");
                }
            }
            l.to_string()
        })
        .collect();
    for (n, (k, v)) in want.iter().enumerate() {
        if !seen[n] {
            lines.push(format!("{k}={v}"));
        }
    }
    io("Write ddraw.ini", fs::write(&path, lines.join("\n") + "\n"))?;
    Ok(if window { "The game will start in a window." } else { "The game will start fullscreen." }.into())
}

/// Replace installed DLLs with the versions in this app; settings files are kept.
pub fn update(i: &Install) -> R {
    check_not_running(i)?;
    let s = read_state(i);
    if s.netfix_outdated {
        set_netfix(i, true)?;
    }
    if s.scaling_outdated {
        io("Write ddraw.dll", fs::write(i.file("ddraw.dll"), payload::DDRAW_DLL))?;
    }
    Ok("Updated to the version included in this app.".into())
}

/// Remove everything this app (or the install scripts) added.
pub fn uninstall(i: &Install) -> R {
    set_display(i, None)?;
    set_netfix(i, false)?;
    Ok("Removed. dhnet.ini and dhnet.log were kept.".into())
}

/// Lutris games run on GE-Proton through umu (Lutris' default): start Darkest Hour.exe the
/// same way, but directly. Skips the GOG launcher Lutris is set up with, Lutris itself and
/// umu's online runtime check (the slow parts). None if umu or Proton is not installed.
#[cfg(not(windows))]
fn umu_command(i: &Install) -> Option<Command> {
    let home = dirs::home_dir()?;
    let prefix = i.prefix.as_ref()?;
    // Lutris' own copy first, then umu-run on PATH (distribution packages; NixOS has no /usr/bin).
    let on_path = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).map(|d| d.join("umu-run")).collect::<Vec<_>>())
        .unwrap_or_default();
    let umu = std::iter::once(home.join(".local/share/lutris/runtime/umu/umu-run"))
        .chain(on_path)
        .chain(std::iter::once(PathBuf::from("/usr/bin/umu-run")))
        .find(|p| p.is_file())?;
    // Newest GE-Proton (GE-Proton11-16 > GE-Proton11-12 > GE-Proton10-25).
    let num = |n: &str| -> Vec<u32> { n.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect() };
    let proton = fs::read_dir(home.join(".local/share/Steam/compatibilitytools.d"))
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("GE-Proton") && e.path().join("proton").is_file())
        .max_by_key(|e| num(&e.file_name().to_string_lossy()))?
        .path();
    let mut c = Command::new(umu);
    c.arg(i.file(EXE))
        .current_dir(&i.dir)
        .env("WINEPREFIX", prefix)
        .env("PROTONPATH", proton)
        .env("GAMEID", "umu-default")
        .env("STORE", "gog")
        .env("UMU_RUNTIME_UPDATE", "0")
        // The game is 32-bit. Without 32-bit graphics drivers (lib32-mesa, often missing)
        // Proton finds no GPU and the game hangs at a white window. WoW64 mode runs it on
        // the normal 64-bit drivers.
        .env("PROTON_USE_WOW64", "1");
    Some(c)
}

fn launch_command(i: &Install) -> Command {
    match &i.launch {
        #[cfg(not(windows))]
        Launch::Lutris(_) if umu_command(i).is_some() => umu_command(i).unwrap(),
        Launch::Lutris(uri) => {
            let mut c = Command::new("lutris");
            c.arg(uri);
            c
        }
        Launch::Wine => {
            let mut c = Command::new("wine");
            c.arg(EXE).current_dir(&i.dir);
            if let Some(p) = &i.prefix {
                c.env("WINEPREFIX", p);
            }
            c
        }
        Launch::Native => {
            let mut c = Command::new(i.file(EXE));
            c.current_dir(&i.dir);
            c
        }
    }
}

/// Like play, but also reports (through the receiver) when the launcher gave up without starting the game.
pub fn play_watched(i: &Install) -> Result<std::sync::mpsc::Receiver<String>, String> {
    let mut cmd = launch_command(i);
    sys::spawn_watched(&mut cmd).map_err(|e| format!("Could not start the game: {e}"))
}
