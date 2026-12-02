//! Saved games: list them, and back them up automatically.
//! The game overwrites a player's save with the host's when the names match, without
//! asking, so the app keeps the last KEEP versions of every save in its own data folder.
use crate::game::Install;
use chrono::{DateTime, Local};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

/// Versions kept per save.
pub const KEEP: usize = 5;

pub struct Save {
    pub name: String,
    pub modified: SystemTime,
    pub size: u64,
    /// In-game date from the save's header, e.g. "4 September 1933".
    pub date: Option<String>,
}

/// settings.cfg lines 14/15: MODDIR folder and selected mod (defaults: Mods, Darkest Hour Full).
fn mod_dirs(i: &Install) -> (String, String) {
    let text = fs::read_to_string(i.dir.join("settings.cfg")).unwrap_or_default();
    let v: Vec<String> = text
        .lines()
        .skip(13)
        .take(2)
        .map(|l| l.split('#').next().unwrap_or("").trim().to_string())
        .collect();
    let get = |n: usize, d: &str| v.get(n).filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| d.into());
    (get(0, "Mods"), get(1, "Darkest Hour Full"))
}

/// The folder the game saves to.
pub fn dir(i: &Install) -> PathBuf {
    let (moddir, m) = mod_dirs(i);
    i.dir.join(moddir).join(m).join("scenarios").join("save games")
}

/// Where this app keeps the backups of the selected mod's saves.
pub fn backup_dir(i: &Install) -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("dhmanager").join("save backups").join(mod_dirs(i).1))
}

/// All saves (NAME.eug), newest first.
pub fn list(i: &Install) -> Vec<Save> {
    let Ok(rd) = fs::read_dir(dir(i)) else { return Vec::new() };
    let mut v: Vec<Save> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().strip_suffix(".eug")?.to_string();
            let md = e.metadata().ok().filter(|m| m.is_file())?;
            Some(Save { date: game_date(&e.path()), name, modified: md.modified().ok()?, size: md.len() })
        })
        .collect();
    v.sort_by_key(|s| std::cmp::Reverse(s.modified));
    v
}

/// The first year/month/day in the header (the "startdate" block, which is the date the
/// game was saved at).
fn game_date(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut head = vec![0; 2048];
    let n = fs::File::open(path).ok()?.read(&mut head).ok()?;
    let text = String::from_utf8_lossy(&head[..n]);
    let field = |key: &str| {
        text.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == key).then(|| v.trim().to_string())
        })
    };
    let (year, month, day) = (field("year")?, field("month")?, field("day")?);
    let mut month = month;
    if let Some(c) = month.get(..1) {
        month = c.to_uppercase() + &month[1..];
    }
    Some(match day.parse::<u32>() {
        Ok(d) if d > 0 => format!("{d} {month} {year}"),
        _ => format!("{month} {year}"),
    })
}

/// "5 minutes ago", "yesterday", "3 days ago", or the date for older saves.
pub fn ago(t: SystemTime) -> String {
    let secs = SystemTime::now().duration_since(t).map(|d| d.as_secs()).unwrap_or(0);
    let plural = |n: u64, w: &str| format!("{n} {w}{} ago", if n == 1 { "" } else { "s" });
    match secs {
        0..60 => "just now".into(),
        60..3600 => plural(secs / 60, "minute"),
        3600..86400 => plural(secs / 3600, "hour"),
        86400..172800 => "yesterday".into(),
        172800..604800 => plural(secs / 86400, "day"),
        _ => DateTime::<Local>::from(t).format("%-d %b %Y").to_string(),
    }
}

pub fn size(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_000_000.0)
}

/// One backup at a time (startup, game closed and Play can overlap).
static BUSY: Mutex<()> = Mutex::new(());

/// Copy every save whose current version is not backed up yet, then drop the oldest
/// beyond KEEP. A version is named after the save's modification time, so an unchanged
/// save is never copied twice. Returns how many saves were backed up.
pub fn backup(i: &Install) -> Result<usize, String> {
    let _busy = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    let root = backup_dir(i).ok_or("No data folder for backups.")?;
    let src = dir(i);
    let mut copied = 0;
    for s in list(i) {
        let stamp = DateTime::<Local>::from(s.modified).format("%Y-%m-%d %H-%M-%S").to_string();
        let to = root.join(&s.name);
        let dest = to.join(format!("{stamp}.eug"));
        if dest.is_file() {
            continue;
        }
        let err = |e: std::io::Error| format!("Could not back up {}: {e}", s.name);
        fs::create_dir_all(&to).map_err(err)?;
        // Copy under a temporary name first: a half-copied file must not count as backed up.
        let tmp = to.join(format!("{stamp}.eug.part"));
        fs::copy(src.join(format!("{}.eug", s.name)), &tmp).map_err(err)?;
        let cfg = src.join(format!("{}.eug.cfg", s.name));
        if cfg.is_file() {
            fs::copy(&cfg, to.join(format!("{stamp}.eug.cfg"))).map_err(err)?;
        }
        fs::rename(&tmp, &dest).map_err(err)?;
        copied += 1;
        prune(&to);
    }
    Ok(copied)
}

/// Keep the newest KEEP versions (names sort by time).
fn prune(dir: &Path) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut stamps: Vec<String> = rd
        .flatten()
        .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".eug").map(str::to_string))
        .collect();
    stamps.sort();
    let old = stamps.len().saturating_sub(KEEP);
    for s in &stamps[..old] {
        let _ = fs::remove_file(dir.join(format!("{s}.eug")));
        let _ = fs::remove_file(dir.join(format!("{s}.eug.cfg")));
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;
    use crate::game::Launch;

    fn install(root: &Path) -> Install {
        Install { dir: root.join("game"), prefix: None, launch: Launch::Native, label: String::new() }
    }

    #[test]
    fn backup_keeps_versions_and_skips_unchanged() {
        let root = std::env::temp_dir().join(format!("dhm-saves-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
        let i = install(&root);
        let saves = dir(&i);
        fs::create_dir_all(&saves).unwrap();
        let header = "name = \"x\" saved = --- header = {\n\tname = \"Grand Campaign\"\n\tstartdate = {\n\t\tyear = 1936\n\t\tmonth = january\n\t\tday = 21\n";
        let save = saves.join("game1.eug");
        fs::write(&save, header).unwrap();
        fs::write(saves.join("game1.eug.cfg"), "cfg").unwrap();

        let l = list(&i);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].date.as_deref(), Some("21 January 1936"));
        assert_eq!(backup(&i).unwrap(), 1);
        assert_eq!(backup(&i).unwrap(), 0, "unchanged save is not copied again");

        // Seven new versions: only KEEP stay.
        for n in 1..=7u64 {
            let t = SystemTime::now() + std::time::Duration::from_secs(n * 10);
            fs::File::options().write(true).open(&save).unwrap().set_modified(t).unwrap();
            assert_eq!(backup(&i).unwrap(), 1);
        }
        let b = backup_dir(&i).unwrap().join("game1");
        let n = |ext: &str| fs::read_dir(&b).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(ext)).count();
        assert_eq!(n(".eug"), KEEP);
        assert_eq!(n(".eug.cfg"), KEEP);
        assert_eq!(n(".part"), 0);
        fs::remove_dir_all(&root).unwrap();
    }
}
