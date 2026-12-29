//! PS5SX3 (the PS3 emulator, github.com/Swordpdf/PS5SX3) and PS5SXP (the PSP
//! emulator, github.com/Swordpdf/PS5SXP).
//!
//! To the console every game runs inside the emulator's own title ID, so the
//! payload can only say "PS5SX3 is running". Neither has a settings page to ask
//! (as PS5SX2 has), so the payload reads which game is running from the log
//! each one writes (its SX3 and SXP commands, payload/emus.c). Should one of
//! them get a page like PS5SX2's, asking it in `fetch` is all that changes.

use crate::http::{self, Fail};
use crate::ps5::{fetch_raw, Unreachable};
use crate::ps5sx2::clean_title;
use regex::Regex;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Duration, Instant, SystemTime};

pub struct Emu {
    /// The payload's command.
    pub command: &'static str,
    pub app_name: &'static str,
    /// "PS3", "PSP".
    pub system: &'static str,
    pub icon_url: &'static str,
    pub menu_text: &'static str,
    /// Under the game's name on the card.
    pub game_label: &'static str,
    /// Covers by game ID, from aldostools' collection (the one webMAN MOD uses).
    pub cover_url: &'static str,
}

pub static PS5SX3: Emu = Emu {
    command: "SX3",
    app_name: "PS5SX3",
    system: "PS3",
    icon_url: "https://raw.githubusercontent.com/Swordpdf/PS5SX3/main/rpcs3/ps5/title/sce_sys/icon0.png",
    menu_text: "Browsing the PS3 library",
    game_label: "PS3 \u{b7} PS5SX3",
    cover_url: "https://raw.githubusercontent.com/aldostools/Resources/main/COV/{serial}.JPG",
};

pub static PS5SXP: Emu = Emu {
    command: "SXP",
    app_name: "PS5SXP",
    system: "PSP",
    icon_url: "https://raw.githubusercontent.com/Swordpdf/PS5SXP/main/sce_sys/icon0.png",
    menu_text: "Browsing the PSP library",
    game_label: "PSP \u{b7} PS5SXP",
    cover_url: "https://raw.githubusercontent.com/aldostools/Resources/main/PSP/{serial}.PNG",
};

/// The emulator a title ID belongs to: PS5SX3 itself (PPSA99303), its disc
/// tiles (PPSA99331-34) and its game tiles on the home screen (PPSA99341-88),
/// all copies of PS5SX3 sharing its data; PS5SXP (PPSA99403).
pub fn which(title_id: &str) -> Option<&'static Emu> {
    let n: u32 = title_id.strip_prefix("PPSA")?.parse().ok().filter(|_| title_id.len() == 9)?;
    match n {
        99303 | 99331..=99334 | 99341..=99388 => Some(&PS5SX3),
        99403 => Some(&PS5SXP),
        _ => None,
    }
}

/// What the emulator is doing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EmuGame {
    pub in_game: bool,
    /// The game's own ID: BLUS30443, ULUS10041.
    pub serial: Option<String>,
    /// From the game itself (PARAM.SFO).
    pub name: Option<String>,
    /// Its Japanese and English names, when PARAM.SFO has them (PS3).
    pub name_ja: Option<String>,
    pub name_en: Option<String>,
    /// What was booted (PS3): a disc image or a folder.
    pub path: Option<String>,
    /// The emulator's run time when the game booted (PS3).
    pub uptime: Option<i64>,
    /// Seconds since the game started (PSP).
    pub age: Option<i64>,
}

impl EmuGame {
    /// What tells one game from another: its ID, else its name.
    pub fn key(&self) -> String {
        if !self.in_game {
            return "menu".into();
        }
        self.serial.clone().or_else(|| self.name.clone()).or_else(|| self.path.clone()).unwrap_or_else(|| "game".into())
    }
}

/// What the emulator is doing. Ok(None) when the payload can't tell: an older
/// payload, or no log where the emulator keeps it.
pub fn fetch(host: &str, port: u16, emu: &Emu) -> Result<Option<EmuGame>, Unreachable> {
    let data = fetch_raw(host, emu.command, port, 5.0)?;
    log::debug!("{} reply: {}", emu.command, crate::logger::repr(&data));
    Ok(parse(&data))
}

fn parse(data: &str) -> Option<EmuGame> {
    let mut game = EmuGame::default();
    let mut state = None;
    let number = |v: &str| v.parse::<i64>().ok().filter(|n| *n >= 0);
    for line in data.lines().skip(1) {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        let value = value.trim();
        let text = || Some(value.to_string()).filter(|v| !v.is_empty());
        match key {
            "STATE" => state = Some(value.to_string()),
            "SERIAL" => game.serial = text().map(|s| s.to_uppercase()),
            "NAME" => game.name = text(),
            "NAMEJA" => game.name_ja = text(),
            "NAMEEN" => game.name_en = text(),
            "PATH" => game.path = text(),
            "UPTIME" => game.uptime = number(value),
            "AGE" => game.age = number(value),
            _ => {}
        }
    }
    match state.as_deref() {
        Some("game") => {
            game.in_game = true;
            Some(game)
        }
        Some("menu") => Some(EmuGame::default()),
        _ => None,
    }
}

/// The game's name: its own, else the one listed for its ID, else from what was
/// booted ("Demon's Souls (USA).iso", or the game's folder), else its ID.
pub fn game_name(emu: &Emu, game: &EmuGame, names: &mut GameNames) -> String {
    if let Some(name) = game.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        return name.to_string();
    }
    if let Some(name) = game.serial.as_deref().and_then(|id| names.by_id(id)) {
        return name;
    }
    if let Some(name) = game.path.as_deref().and_then(name_from_path) {
        return name;
    }
    game.serial.clone().unwrap_or_else(|| format!("{} game", emu.system))
}

/// "BLUS30057", "BLUS-30057 " or "BLUS30057-" in front of a name.
static ID_PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Z]{4}[-_]?\d{5}(?:[\s._-]+|$|\b)").unwrap());

/// What's left of "BLUS30057.iso" without its ID.
fn is_extension(s: &str) -> bool {
    ["iso", "bin", "pkg", "img"].iter().any(|e| s.eq_ignore_ascii_case(e))
}

fn name_from_path(path: &str) -> Option<String> {
    let parts: Vec<&str> = path.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    // A folder game is booted from <game>/PS3_GAME/USRDIR/EBOOT.BIN, or from
    // <game>/USRDIR/EBOOT.BIN: the game's folder is the name.
    let mut i = parts.len();
    while i > 0 {
        let part = parts[i - 1];
        let upper = part.to_uppercase();
        if ["EBOOT.BIN", "USRDIR", "PS3_GAME"].contains(&upper.as_str()) {
            i -= 1;
            continue;
        }
        // An installed game's folder is its ID (dev_hdd0/game/NPUB30910): no name.
        let looks_like_id = part.len() == 9 && part[..4].chars().all(|c| c.is_ascii_uppercase()) && part[4..].chars().all(|c| c.is_ascii_digit());
        if looks_like_id || upper.starts_with("DEV_") {
            return None;
        }
        // "BLUS30057.iso" and "BLUS30057-[Army of Two]": an ID isn't a name.
        let bare = clean_title(part);
        let name = match ID_PREFIX.find(&bare).or_else(|| ID_PREFIX.find(part)) {
            Some(id) => {
                let from = if ID_PREFIX.is_match(&bare) && bare.len() > id.end() { &bare } else { part };
                let rest = ID_PREFIX.replace(from, "");
                let rest = rest.trim();
                match rest.strip_prefix('[').and_then(|r| r.split(']').next()) {
                    Some(inside) => inside.trim().to_string(),
                    None => clean_title(rest),
                }
            }
            None => bare,
        };
        return Some(name).filter(|n| n.chars().any(char::is_alphanumeric) && !is_extension(n));
    }
    None
}

/// The game's cover by its ID, e.g. BCUS98232. Ok(None): the collection has
/// none. Err: couldn't ask (offline), so it's worth asking again later.
pub fn cover_by_serial(emu: &Emu, serial: &str) -> Result<Option<String>, Fail> {
    // It becomes part of an address.
    if serial.is_empty() || !serial.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Ok(None);
    }
    let url = emu.cover_url.replace("{serial}", serial);
    match http::head(&url, 5.0) {
        Ok(()) => Ok(Some(url)),
        Err(Fail::Status(404)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// A game's name for searching: without the trademark signs a PARAM.SFO has
/// ("God of War: Ascension™").
pub fn search_name(name: &str) -> String {
    name.replace(['™', '®', '©'], "").split_whitespace().collect::<Vec<_>>().join(" ")
}

// --- Lists kept on disk ------------------------------------------------------------

/// A list from the web that's searched on disk rather than held in memory, and
/// fetched again after a week.
#[derive(Default)]
pub(crate) struct ListFile {
    url: &'static str,
    file: &'static str,
    what: &'static str,
    looks_right: Option<fn(&str) -> bool>,
    /// Keeps only what's needed of it.
    convert: Option<fn(&str) -> String>,
    tried: Option<Instant>,
}

const LIST_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
/// After a failed download, how long to wait before trying again.
const LIST_RETRY: Duration = Duration::from_secs(10 * 60);

impl ListFile {
    pub(crate) fn new(url: &'static str, file: &'static str, what: &'static str, looks_right: fn(&str) -> bool) -> Self {
        ListFile { url, file, what, looks_right: Some(looks_right), convert: None, tried: None }
    }

    pub(crate) fn converted(
        url: &'static str,
        file: &'static str,
        what: &'static str,
        looks_right: fn(&str) -> bool,
        convert: fn(&str) -> String,
    ) -> Self {
        ListFile { convert: Some(convert), ..Self::new(url, file, what, looks_right) }
    }

    /// The list on disk, downloaded first if it's missing or old. An old copy
    /// is better than none when the download fails.
    pub(crate) fn path(&mut self) -> Option<PathBuf> {
        let path = crate::covers::cache_dir()?.join(self.file);
        let fresh = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age < LIST_MAX_AGE);
        if !fresh && self.tried.is_none_or(|t| t.elapsed() >= LIST_RETRY) {
            self.tried = Some(Instant::now());
            match http::get_text(self.url, &[], 30.0) {
                Ok(text) if self.looks_right.is_some_and(|ok| ok(&text)) => {
                    let text = self.convert.map(|c| c(&text)).unwrap_or(text);
                    let _ = std::fs::create_dir_all(path.parent()?);
                    let tmp = path.with_extension("txt.tmp");
                    if std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &path)).is_ok() {
                        log::info!("{} saved", self.what);
                    }
                }
                Ok(_) => log::warn!("{} isn't what was expected", self.what),
                Err(e) => log::warn!("couldn't get {}: {e}", self.what),
            }
        }
        path.exists().then_some(path)
    }
}

pub(crate) fn find_line<T>(path: &std::path::Path, wanted: impl Fn(&str) -> Option<T>) -> Option<T> {
    let file = std::fs::File::open(path).ok()?;
    BufReader::new(file).lines().map_while(Result::ok).find_map(|line| wanted(&line))
}

// --- Names by game ID --------------------------------------------------------------
//
// aldostools' title list, next to the covers: "BLUS30057 Army of TWO™", about
// 17,000 PS3 and PSP games. For a game whose own name can't be read, such as an
// encrypted disc image named after its ID.

const NAMES_URL: &str = "https://raw.githubusercontent.com/aldostools/Resources/main/titleid.txt";

pub struct GameNames {
    list: ListFile,
}

impl GameNames {
    pub fn new() -> Self {
        GameNames { list: ListFile::new(NAMES_URL, "game-names.txt", "the list of PS3 and PSP names", |t| t.contains("BLUS30443 ")) }
    }

    /// The list's file, for finding a game's other regions (regions.rs).
    pub fn list(&mut self) -> Option<PathBuf> {
        self.list.path()
    }

    pub fn by_id(&mut self, id: &str) -> Option<String> {
        let path = self.list.path()?;
        find_line(&path, |line| name_of(line, id))
    }
}

impl Default for GameNames {
    fn default() -> Self {
        Self::new()
    }
}

/// The name in a line of the list, if the line is that game's.
fn name_of(line: &str, id: &str) -> Option<String> {
    let name = clean_title(line.strip_prefix(id)?.strip_prefix(' ')?);
    Some(name.trim().to_string()).filter(|n| !n.is_empty())
}

// --- PSP covers ------------------------------------------------------------------
//
// PS5SXP ships a list of which picture on LaunchBox's Games Database belongs to
// which PSP game, made from LaunchBox's metadata: "ULUS10041 f=<front>* b=..."
// (* marks a picture from the game's own region). The card uses the same front
// cover PS5SXP shows on its shelf. The list (about 800 KB) is kept on disk and
// searched there, and fetched again after a week.

const PSP_LIST_URL: &str = "https://raw.githubusercontent.com/Swordpdf/PS5SXP/main/overlay/assets/psp-covers.txt";
/// LaunchBox's two image servers, with the same pictures.
const LAUNCHBOX: [&str; 2] = ["https://images.launchbox-app.com/", "https://gamesdb-images.launchbox.gg/"];

#[derive(Default)]
pub struct PspCovers {
    found: HashMap<String, Vec<String>>,
    list: ListFile,
}

impl PspCovers {
    pub fn new() -> Self {
        PspCovers {
            found: HashMap::new(),
            list: ListFile::new(PSP_LIST_URL, "psp-covers.txt", "PS5SXP's PSP cover list", |t| t.contains(" f=")),
        }
    }

    /// The front cover of a PSP game, by its disc ID: the address on each of
    /// LaunchBox's servers (empty when the list has none).
    pub fn front(&mut self, serial: &str) -> Vec<String> {
        self.look_up(serial, false)
    }

    /// The same, but only a picture from the ID's own region.
    pub fn front_of_region(&mut self, serial: &str) -> Vec<String> {
        self.look_up(serial, true)
    }

    fn look_up(&mut self, serial: &str, own_region: bool) -> Vec<String> {
        let key = format!("{serial}{}", if own_region { "*" } else { "" });
        if let Some(found) = self.found.get(&key) {
            return found.clone();
        }
        // Without the list (offline) nothing is remembered: ask again next time.
        let Some(path) = self.list.path() else { return Vec::new() };
        let found: Vec<String> = find_line(&path, |line| front_of(line, serial, own_region))
            .map(|file| LAUNCHBOX.iter().map(|server| format!("{server}{file}")).collect())
            .unwrap_or_default();
        log::debug!("PSP cover for {serial}: {found:?}");
        self.found.insert(key, found.clone());
        found
    }
}

/// The front picture's file name in a line of the list, if the line is that game's.
fn front_of(line: &str, serial: &str, own_region: bool) -> Option<String> {
    let rest = line.strip_prefix(serial)?.strip_prefix(' ')?;
    rest.split(' ')
        .find_map(|part| part.strip_prefix("f="))
        .filter(|f| !own_region || f.ends_with('*'))
        .map(|f| f.trim_end_matches('*').to_string())
        // It becomes part of an address.
        .filter(|f| !f.is_empty() && f.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_title_ids() {
        assert_eq!(which("PPSA99303").map(|e| e.app_name), Some("PS5SX3"));
        assert_eq!(which("PPSA99341").map(|e| e.app_name), Some("PS5SX3"));
        assert_eq!(which("PPSA99388").map(|e| e.app_name), Some("PS5SX3"));
        assert_eq!(which("PPSA99332").map(|e| e.app_name), Some("PS5SX3"));
        assert_eq!(which("PPSA99403").map(|e| e.app_name), Some("PS5SXP"));
        assert!(which("PPSA99339").is_none() && which("PPSA99389").is_none() && which("PPSA99203").is_none());
    }

    #[test]
    fn reads_the_payload() {
        let ps3 = parse("GAME PPSA99303 80\nSTATE game\nSERIAL BLUS30443\nNAME Demon's Souls\nPATH /data/x.iso\nUPTIME 63\n").unwrap();
        assert!(ps3.in_game);
        assert_eq!((ps3.serial.as_deref(), ps3.name.as_deref(), ps3.uptime), (Some("BLUS30443"), Some("Demon's Souls"), Some(63)));
        assert_eq!(parse("GAME PPSA99403 5\nSTATE menu\n"), Some(EmuGame::default()));
        // An older payload: no answer to the command.
        assert_eq!(parse("GAME PPSA99403 5\n"), None);
        assert_eq!(parse("GAME PPSA99403 5\nSTATE unknown\n"), None);
    }

    #[test]
    fn names_a_game_from_the_list() {
        assert_eq!(name_of("BLUS30057 Army of TWO™\r", "BLUS30057").as_deref(), Some("Army of TWO™"));
        assert_eq!(name_of("ULUS10041 Grand Theft Auto Liberty City Stories [PSP]", "ULUS10041").as_deref(), Some("Grand Theft Auto Liberty City Stories"));
        assert_eq!(name_of("BLUS30057 Army of TWO™", "BLUS30058"), None);
    }

    #[test]
    fn an_id_is_not_a_name() {
        assert_eq!(name_from_path("/data/games/BLUS30057.iso"), None);
        assert_eq!(name_from_path("/data/games/BLUS30057/PS3_GAME/USRDIR/EBOOT.BIN"), None);
        assert_eq!(name_from_path("/data/games/BLUS30057-[Army of Two]/PS3_GAME/USRDIR/EBOOT.BIN").as_deref(), Some("Army of Two"));
        assert_eq!(name_from_path("/data/games/BLUS30057 Army of Two (USA).iso").as_deref(), Some("Army of Two"));
        assert_eq!(name_from_path("/data/games/Army of Two [BLUS30057].iso").as_deref(), Some("Army of Two"));
    }

    #[test]
    fn names_a_game_without_param_sfo() {
        // No list to look in.
        let mut names = GameNames { list: ListFile { tried: Some(Instant::now()), file: "no-such-list.txt", ..Default::default() } };
        let g = |path: &str| EmuGame { in_game: true, path: Some(path.into()), serial: Some("BLUS30443".into()), ..Default::default() };
        assert_eq!(game_name(&PS5SX3, &g("/data/games/Demon's Souls (USA).iso"), &mut names), "Demon's Souls");
        assert_eq!(game_name(&PS5SX3, &g("/mnt/usb0/PS3/Demon's Souls [BLUS30443]/PS3_GAME/USRDIR/EBOOT.BIN"), &mut names), "Demon's Souls");
        assert_eq!(game_name(&PS5SX3, &g("/data/rpcs3/dev_hdd0/game/NPUB30910/USRDIR/EBOOT.BIN"), &mut names), "BLUS30443");
        let named = EmuGame { name: Some("Journey".into()), ..g("/x/NPUB30910/USRDIR/EBOOT.BIN") };
        assert_eq!(game_name(&PS5SX3, &named, &mut names), "Journey");
    }

    #[test]
    fn searches_without_trademark_signs() {
        assert_eq!(search_name("God of War: Ascension™"), "God of War: Ascension");
        assert_eq!(search_name("MotorStorm® Apocalypse ™"), "MotorStorm Apocalypse");
    }

    #[test]
    fn finds_a_psp_front_cover() {
        let line = "UCAS40018 f=842c6f8a-b905-4d27-97fa-a236a52d9ab8.jpg* b=62d266f8.jpg s=c67fb192.png";
        assert_eq!(front_of(line, "UCAS40018", true).as_deref(), Some("842c6f8a-b905-4d27-97fa-a236a52d9ab8.jpg"));
        assert_eq!(front_of(line, "UCAS4001", false), None);
        assert_eq!(front_of("UCAS40018 f=../evil b=x.jpg", "UCAS40018", false), None);
        assert_eq!(front_of("UCAS40018 f=a.jpg b=x.jpg*", "UCAS40018", true), None);
    }
}
