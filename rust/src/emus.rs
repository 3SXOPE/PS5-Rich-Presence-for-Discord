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
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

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

/// The game's name: its own, else from what was booted ("Demon's Souls
/// (USA).iso", or the game's folder), else its ID.
pub fn game_name(emu: &Emu, game: &EmuGame) -> String {
    if let Some(name) = game.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        return name.to_string();
    }
    if let Some(name) = game.path.as_deref().and_then(name_from_path) {
        return name;
    }
    game.serial.clone().unwrap_or_else(|| format!("{} game", emu.system))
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
        let name = clean_title(part);
        return Some(name).filter(|n| !n.is_empty());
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
const PSP_LIST_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);

#[derive(Default)]
pub struct PspCovers {
    found: HashMap<String, Vec<String>>,
    fetched: bool,
}

impl PspCovers {
    pub fn new() -> Self {
        Self::default()
    }

    fn list_file(&mut self) -> Option<PathBuf> {
        let path = crate::covers::cache_dir()?.join("psp-covers.txt");
        let fresh = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age < PSP_LIST_MAX_AGE);
        if !fresh && !self.fetched {
            self.fetched = true;
            match http::get_text(PSP_LIST_URL, &[], 30.0) {
                Ok(text) if text.starts_with('#') || text.contains(" f=") => {
                    let _ = std::fs::create_dir_all(path.parent()?);
                    let tmp = path.with_extension("txt.tmp");
                    if std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &path)).is_ok() {
                        log::info!("PS5SXP's PSP cover list saved");
                    }
                }
                Ok(_) => log::warn!("PS5SXP's PSP cover list isn't what was expected"),
                Err(e) => log::warn!("couldn't get PS5SXP's PSP cover list: {e}"),
            }
        }
        path.exists().then_some(path)
    }

    /// The front cover of a PSP game, by its disc ID: the address on each of
    /// LaunchBox's servers (empty when the list has none).
    pub fn front(&mut self, serial: &str) -> Vec<String> {
        if let Some(found) = self.found.get(serial) {
            return found.clone();
        }
        let found: Vec<String> = self
            .list_file()
            .and_then(|path| std::fs::File::open(path).ok())
            .and_then(|file| BufReader::new(file).lines().map_while(Result::ok).find_map(|line| front_of(&line, serial)))
            .map(|file| LAUNCHBOX.iter().map(|server| format!("{server}{file}")).collect())
            .unwrap_or_default();
        log::debug!("PSP cover for {serial}: {found:?}");
        self.found.insert(serial.to_string(), found.clone());
        found
    }
}

/// The front picture's file name in a line of the list, if the line is that game's.
fn front_of(line: &str, serial: &str) -> Option<String> {
    let rest = line.strip_prefix(serial)?.strip_prefix(' ')?;
    rest.split(' ')
        .find_map(|part| part.strip_prefix("f="))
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
    fn names_a_game_without_param_sfo() {
        let g = |path: &str| EmuGame { in_game: true, path: Some(path.into()), serial: Some("BLUS30443".into()), ..Default::default() };
        assert_eq!(game_name(&PS5SX3, &g("/data/games/Demon's Souls (USA).iso")), "Demon's Souls");
        assert_eq!(game_name(&PS5SX3, &g("/mnt/usb0/PS3/Demon's Souls [BLUS30443]/PS3_GAME/USRDIR/EBOOT.BIN")), "Demon's Souls");
        assert_eq!(game_name(&PS5SX3, &g("/data/rpcs3/dev_hdd0/game/NPUB30910/USRDIR/EBOOT.BIN")), "BLUS30443");
        let named = EmuGame { name: Some("Journey".into()), ..g("/x/NPUB30910/USRDIR/EBOOT.BIN") };
        assert_eq!(game_name(&PS5SX3, &named), "Journey");
    }

    #[test]
    fn searches_without_trademark_signs() {
        assert_eq!(search_name("God of War: Ascension™"), "God of War: Ascension");
        assert_eq!(search_name("MotorStorm® Apocalypse ™"), "MotorStorm Apocalypse");
    }

    #[test]
    fn finds_a_psp_front_cover() {
        let line = "UCAS40018 f=842c6f8a-b905-4d27-97fa-a236a52d9ab8.jpg* b=62d266f8.jpg s=c67fb192.png";
        assert_eq!(front_of(line, "UCAS40018").as_deref(), Some("842c6f8a-b905-4d27-97fa-a236a52d9ab8.jpg"));
        assert_eq!(front_of(line, "UCAS4001"), None);
        assert_eq!(front_of("UCAS40018 f=../evil b=x.jpg", "UCAS40018"), None);
    }
}
