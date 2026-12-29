//! Which region's box art and name an emulator's game is shown with.
//!
//! Each region's release of a PS2, PS3 or PSP game has its own ID (Army of Two
//! is BLUS30057 in the US, BLES00168 in Europe, BLJM60069 in Japan), and covers
//! are kept by ID. So the cover of another region is found by looking up the
//! game's name in a list of names by ID, and then the IDs of that region with
//! the same name. A game released there under another name isn't found; it
//! keeps its own cover.
//!
//! A Switch game has the same program ID everywhere, but its eShop icon can
//! differ; lists/switch-icons.txt in the project has those by region,
//! and lists/switch-names.txt the names.

use crate::emus::{find_line, ListFile};
use regex::Regex;
use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Region {
    Usa,
    Europe,
    Japan,
    /// Asia and Korea.
    Asia,
}

/// The choices, as saved, with how they're shown. "own": the region of the
/// copy that's running.
pub const CHOICES: [(&str, &str); 5] =
    [("own", "The game's own"), ("usa", "USA"), ("europe", "Europe"), ("japan", "Japan"), ("asia", "Asia")];

pub fn parse(choice: &str) -> Option<Region> {
    match choice {
        "usa" => Some(Region::Usa),
        "europe" => Some(Region::Europe),
        "japan" => Some(Region::Japan),
        "asia" => Some(Region::Asia),
        _ => None,
    }
}

/// A game ID the way settings and lists keep it: "SLUS-20312" -> "SLUS20312".
pub fn plain_id(serial: &str) -> String {
    serial.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase()
}

/// The region a PS2, PS3 or PSP game ID belongs to.
pub fn of_id(id: &str) -> Option<Region> {
    if id.len() != 9 || !id.is_ascii() || !id[4..].bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    match &id[..4] {
        // PS2 (and the few odd Japanese ones).
        "SLUS" | "SCUS" => return Some(Region::Usa),
        "SLES" | "SCES" => return Some(Region::Europe),
        "SLPS" | "SLPM" | "SCPS" | "SCPM" | "PBPX" | "TCPS" => return Some(Region::Japan),
        "SLAJ" | "SCAJ" | "SLKA" | "SCKA" | "SCCS" => return Some(Region::Asia),
        _ => {}
    }
    // PS3 and PSP: BLUS, BCES, NPJB, ULKS... the third letter is the region.
    match id.as_bytes()[2] {
        b'U' => Some(Region::Usa),
        b'E' => Some(Region::Europe),
        b'J' => Some(Region::Japan),
        b'A' | b'H' | b'K' => Some(Region::Asia),
        _ => None,
    }
}

/// A name reduced to what's the same in every region: no signs, brackets,
/// accents or punctuation.
fn same_name(name: &str) -> String {
    let mut plain = String::new();
    let mut depth = 0;
    let unsigned: String = name.chars().map(|c| if "™®©".contains(c) { ' ' } else { c }).collect();
    for c in unsigned.nfkd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)) {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = (depth - 1).max(0),
            _ if depth > 0 => {}
            '&' => plain.push_str(" and "),
            '\'' | '’' => {}
            c if c.is_alphanumeric() => plain.extend(c.to_lowercase()),
            _ => plain.push(' '),
        }
    }
    let words: Vec<&str> = plain.split_whitespace().collect();
    let words = if words.len() > 1 && words[0] == "the" { &words[1..] } else { &words[..] };
    let words: Vec<&str> = words
        .iter()
        .enumerate()
        .map(|(i, w)| match *w {
            "ii" if i > 0 => "2",
            "iii" if i > 0 => "3",
            "iv" if i > 0 => "4",
            w => w,
        })
        .collect();
    // Series with another name in Japan and the same numbers.
    let name = format!(" {} ", words.join(" "));
    name.replace(" biohazard ", " resident evil ").replace(" rockman ", " mega man ").replace(" megaman ", " mega man ").trim().to_string()
}

/// Whether two names differ in more than signs, case and spaces.
pub fn differ(a: &str, b: &str) -> bool {
    let words = |n: &str| same_name(n).replace(' ', "");
    // "Biohazard 5" and "Resident Evil 5" are the same game, not the same name.
    let series = |n: &str| ["biohazard", "rockman"].iter().any(|w| n.to_lowercase().contains(w));
    words(a) != words(b) || series(a) != series(b)
}

/// Written in Latin letters: readable as an English name.
pub fn is_latin(name: &str) -> bool {
    !name.is_empty() && !name.chars().any(|c| c.is_alphabetic() && c > '\u{24f}' && !('\u{2160}'..='\u{217f}').contains(&c))
}

/// Has Japanese letters or characters.
pub fn is_japanese(name: &str) -> bool {
    name.chars().any(|c| matches!(c, '\u{3041}'..='\u{30fa}' | '\u{4e00}'..='\u{9fff}' | '\u{ff66}'..='\u{ff9d}'))
}

/// Not the game's own box: tried last.
fn is_extra(name: &str) -> bool {
    let n = name.to_lowercase();
    ["[demo", "(demo", "trial", "[beta", "(beta", "taikenban"].iter().any(|w| n.contains(w))
}

/// The names listed for an ID: the game's own, then (PS2) the English one.
fn names_of_id(list: &Path, id: &str) -> Vec<String> {
    find_line(list, |line| {
        let rest = line.trim_end().strip_prefix(id)?.strip_prefix(' ')?;
        Some(rest.split('\t').map(|n| crate::ps5sx2::clean_title(n).trim().to_string()).filter(|n| !n.is_empty()).collect())
    })
    .unwrap_or_default()
}

static BIOHAZARD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bbiohazard\b").unwrap());
static ROCKMAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\brockman\b").unwrap());

/// A game only sold in Japan, with its series' name elsewhere: "Biohazard 5
/// Alternative Edition" -> "Resident Evil 5 Alternative Edition".
fn western_series(name: &str) -> String {
    ROCKMAN.replace(&BIOHAZARD.replace(name, "Resident Evil"), "Mega Man").into_owned()
}

/// The game's name in a region, from a list of names by ID: that of its release
/// there, else (USA, Europe) its English name.
pub fn listed_title(list: &Path, id: &str, wanted: Region) -> Option<String> {
    let own = names_of_id(list, id);
    if of_id(id) == Some(wanted) {
        if let Some(name) = own.first() {
            return Some(name.clone());
        }
    }
    let there = siblings(list, id, wanted);
    there
        .first()
        .and_then(|other| names_of_id(list, other).into_iter().next())
        .or_else(|| own.into_iter().find(|n| matches!(wanted, Region::Usa | Region::Europe) && is_latin(n)).map(|n| western_series(&n)))
}

/// The same game's IDs in another region, best first: the same kind of release
/// (disc or download) before the other, the plain edition before the "Best"
/// and Platinum ones, the first release before later ones.
fn siblings(list: &Path, id: &str, wanted: Region) -> Vec<String> {
    let names = |line: &str| -> Option<(String, Vec<String>)> {
        let (id, rest) = line.trim_end().split_once(' ')?;
        // A Japanese game may have two names: "SLPS25050 ファイナルファンタジーⅩ<tab>Final Fantasy X".
        Some((id.to_string(), rest.split('\t').map(String::from).collect()))
    };
    let lines = || std::fs::File::open(list).ok().map(|f| BufReader::new(f).lines().map_while(Result::ok));
    let Some(all) = lines() else { return Vec::new() };
    let own: HashSet<String> = all
        .filter(|l| l.starts_with(id))
        .filter_map(|l| names(&l))
        .filter(|(i, _)| i == id)
        .flat_map(|(_, n)| n)
        .map(|n| same_name(&n))
        .filter(|n| !n.is_empty())
        .collect();
    if own.is_empty() {
        return Vec::new();
    }
    let download = |id: &str| id.starts_with("NP");
    let Some(all) = lines() else { return Vec::new() };
    let mut found: Vec<(bool, bool, bool, String)> = all
        .filter_map(|l| names(&l))
        .filter(|(i, _)| i != id && of_id(i) == Some(wanted))
        .filter(|(_, n)| n.iter().any(|n| own.contains(&same_name(n))))
        .map(|(i, n)| {
            let first = n.first().map(String::as_str).unwrap_or("");
            (is_extra(first), download(&i) != download(id), first.contains(['[', '(']), i)
        })
        .collect();
    found.sort();
    found.dedup();
    found.into_iter().map(|f| f.3).collect()
}

// --- PS2 names ---------------------------------------------------------------------

const PS2_INDEX: &str = "https://raw.githubusercontent.com/PCSX2/pcsx2/master/bin/resources/GameIndex.yaml";

/// PCSX2's game index (12,800 PS2 games with their fixes) reduced to
/// "SLUS20312 Final Fantasy X", with the English name after a tab when it has one.
fn ps2_names(yaml: &str) -> String {
    let mut out = String::new();
    let (mut id, mut name, mut english) = (String::new(), String::new(), String::new());
    let value = |v: &str| v.trim().trim_matches('"').replace(['\t', '\n'], " ");
    let mut flush = |id: &mut String, name: &mut String, english: &mut String| {
        if !id.is_empty() && !name.is_empty() {
            out.push_str(&format!("{id} {name}"));
            if !english.is_empty() {
                out.push_str(&format!("\t{english}"));
            }
            out.push('\n');
        }
        (id.clear(), name.clear(), english.clear());
    };
    for line in yaml.lines() {
        if let Some(v) = line.strip_prefix("  name: ") {
            name = value(v);
        } else if let Some(v) = line.strip_prefix("  name-en: ") {
            english = value(v);
        } else if !line.starts_with([' ', '#']) && line.contains(':') {
            flush(&mut id, &mut name, &mut english);
            id = plain_id(line.split(':').next().unwrap_or(""));
        }
    }
    flush(&mut id, &mut name, &mut english);
    out
}

// --- Switch icons --------------------------------------------------------------------

/// Made by tools/make_switch_lists.py from github.com/blawar/titledb.
const SWITCH_ICONS: &str = "https://raw.githubusercontent.com/3SXOPE/PS5-Rich-Presence-for-Discord/main/lists/switch-icons.txt";
const SWITCH_NAMES: &str = "https://raw.githubusercontent.com/3SXOPE/PS5-Rich-Presence-for-Discord/main/lists/switch-names.txt";
/// Made by tools/make_japanese_names.py from the Media Arts Database.
const JAPANESE_NAMES: &str = "https://raw.githubusercontent.com/3SXOPE/PS5-Rich-Presence-for-Discord/main/lists/japanese-names.txt";
/// In the lists' first line.
const NINTENDO_MARK: &str = "blawar/titledb";
const NINTENDO_CDN: &str = "https://img-eshop.cdn.nintendo.net/i/";

/// A Switch game whose icon or name isn't the same in every region: each for
/// USA, Europe, Japan, Asia, and empty where the game isn't sold or it's the
/// same everywhere.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SwitchGame {
    pub program_id: String,
    icons: [String; 4],
    names: [String; 4],
}

impl SwitchGame {
    pub fn icon(&self, region: Region) -> Option<String> {
        let icon = &self.icons[region as usize];
        (!icon.is_empty()).then(|| format!("{NINTENDO_CDN}{icon}"))
    }

    pub fn name(&self, region: Region) -> Option<String> {
        let at = |r: Region| Some(self.names[r as usize].clone()).filter(|n| !n.is_empty());
        match region {
            Region::Usa => at(Region::Usa).or_else(|| at(Region::Europe)),
            Region::Europe => at(Region::Europe).or_else(|| at(Region::Usa)),
            other => at(other),
        }
    }
}

/// The last four fields of a line, one for each region.
fn by_region(line: &str) -> Option<[String; 4]> {
    let f: Vec<&str> = line.trim_end_matches(['\r', '\n']).split('\t').collect();
    let last: [&str; 4] = f.get(f.len().checked_sub(4)?..)?.try_into().ok()?;
    Some(last.map(String::from))
}

/// "0100F2C0115B6000"
pub fn is_program_id(id: &str) -> bool {
    id.len() == 16 && id.starts_with("01") && id.bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
}

/// The game's own ID from that of an update or add-on ("...800" -> "...000").
fn base_program_id(id: &str) -> Option<String> {
    let id = id.to_uppercase();
    is_program_id(&id).then(|| format!("{}000", &id[..13]))
}

fn switch_game(icon_list: &Path, name_list: &Path, program_id: Option<&str>, name: &str) -> Option<SwitchGame> {
    let id = program_id.and_then(base_program_id).or_else(|| {
        let name = same_name(name);
        let find = |list: &Path| {
            find_line(list, |l| {
                let mut f = l.trim_end().split('\t');
                let id = f.next().filter(|id| is_program_id(id))?;
                f.any(|n| same_name(n) == name).then(|| id.to_string())
            })
        };
        if name.is_empty() { None } else { find(name_list).or_else(|| find(icon_list)) }
    })?;
    let line = |list: &Path| find_line(list, |l| l.starts_with(&id).then(|| by_region(l)).flatten());
    // Icons become part of an address.
    let fine = |i: &String| i.chars().all(|c| c.is_ascii_alphanumeric() || c == '.');
    let icons = line(icon_list).filter(|icons| icons.iter().all(fine));
    let names = line(name_list);
    if icons.is_none() && names.is_none() {
        return None;
    }
    Some(SwitchGame { program_id: id, icons: icons.unwrap_or_default(), names: names.unwrap_or_default() })
}

pub struct RegionLists {
    ps2: ListFile,
    switch_icons: ListFile,
    switch_names: ListFile,
    japanese: ListFile,
}

impl RegionLists {
    pub fn new() -> Self {
        RegionLists {
            ps2: ListFile::converted(PS2_INDEX, "ps2-names.txt", "the list of PS2 names", |t| t.contains("SLUS-20312:"), ps2_names),
            switch_icons: ListFile::new(SWITCH_ICONS, "switch-icons.txt", "the list of Switch icons by region", |t| t.contains(NINTENDO_MARK)),
            switch_names: ListFile::new(SWITCH_NAMES, "switch-names.txt", "the list of Switch names by region", |t| t.contains(NINTENDO_MARK)),
            japanese: ListFile::new(JAPANESE_NAMES, "japanese-names.txt", "the list of Japanese names", |t| t.contains("mediaarts-db")),
        }
    }

    /// The same PS2 game's serials ("SLES-50494") in another region. None when
    /// the list couldn't be had (offline).
    pub fn ps2(&mut self, id: &str, wanted: Region) -> Option<Vec<String>> {
        let list = self.ps2.path()?;
        Some(siblings(&list, id, wanted).into_iter().map(|i| format!("{}-{}", &i[..4], &i[4..])).collect())
    }

    /// A game's name in Japanese letters, by any region's ID (or a Switch program
    /// ID). Err: the list couldn't be had (offline).
    pub fn japanese(&mut self, id: &str) -> Result<Option<String>, ()> {
        let list = self.japanese.path().ok_or(())?;
        Ok(names_of_id(&list, id).into_iter().next())
    }

    /// The list of PS2 names by ID. None when it couldn't be had (offline).
    pub fn ps2_list(&mut self) -> Option<PathBuf> {
        self.ps2.path()
    }

    /// A Switch game by its program ID, else its name, if its icon or name
    /// differs by region. Err: the lists couldn't be had (offline).
    pub fn switch(&mut self, program_id: Option<&str>, name: &str) -> Result<Option<SwitchGame>, ()> {
        let (icons, names) = (self.switch_icons.path().ok_or(())?, self.switch_names.path().ok_or(())?);
        Ok(switch_game(&icons, &names, program_id, name))
    }

    /// The same PS3 or PSP game's IDs in another region, from the title list.
    pub fn from_titles(list: &Path, id: &str, wanted: Region) -> Vec<String> {
        siblings(list, id, wanted)
    }
}

impl Default for RegionLists {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_regions() {
        for (id, r) in [("BLUS30057", Region::Usa), ("BCES01741", Region::Europe), ("NPJB00488", Region::Japan), ("BLKS20041", Region::Asia),
                        ("ULUS10041", Region::Usa), ("ULJM05800", Region::Japan), ("UCAS40015", Region::Asia),
                        ("SLUS20312", Region::Usa), ("SLES50494", Region::Europe), ("SLPS25050", Region::Japan), ("SCAJ20001", Region::Asia)] {
            assert_eq!(of_id(id), Some(r), "{id}");
        }
        assert_eq!(of_id("SLUS-20312"), None);
        assert_eq!(plain_id("SLUS-20312"), "SLUS20312");
    }

    #[test]
    fn names_match_across_regions() {
        assert_eq!(same_name("Army of TWO™"), same_name("Army of Two"));
        assert_eq!(same_name("Killzone®3"), same_name("KILLZONE 3 [PlayStation®3 the Best]"));
        assert_eq!(same_name("ファイナルファンタジーⅩ"), same_name("ファイナルファンタジーX"));
        assert_eq!(same_name("God of War II"), same_name("God of War 2"));
        assert_eq!(same_name("Biohazard 4"), same_name("Resident Evil 4"));
        assert_ne!(same_name("God of War"), same_name("God of War II"));
    }

    #[test]
    fn finds_the_other_regions_ids() {
        let dir = std::env::temp_dir().join(format!("presence5-regions-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let list = dir.join("list.txt");
        std::fs::write(&list, "BLUS30057 Army of TWO™\r\nNPEB90001 Army of Two [Demo]\r\nBLES00168 Army of Two\r\nBLES00001 Army of Two [Platinum]\r\nBLES00999 Army of Two: The 40th Day\r\nBLJM60069 Army of Two\r\n").unwrap();
        assert_eq!(siblings(&list, "BLUS30057", Region::Europe), ["BLES00168", "BLES00001", "NPEB90001"]);
        assert_eq!(siblings(&list, "BLUS30057", Region::Japan), ["BLJM60069"]);
        assert!(siblings(&list, "BLUS30057", Region::Asia).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn finds_a_switch_games_icons_and_names() {
        let dir = std::env::temp_dir().join(format!("presence5-switch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (icons, names) = (dir.join("icons.txt"), dir.join("names.txt"));
        std::fs::write(&icons, "# from github.com/blawar/titledb\n0100A3D008C5C000\tPokémon™ Scarlet\tポケットモンスター スカーレット\tus.jpg\tus.jpg\tjp.jpg\t\n0100000000020000\tBad\t\t../x\t\t\t\n").unwrap();
        std::fs::write(&names, "# from github.com/blawar/titledb\n0100000000010000\tSuper Mario Odyssey™\t\tスーパーマリオ オデッセイ\t\n0100A3D008C5C000\tPokémon™ Scarlet\tPokémon Scarlet\tポケットモンスター スカーレット\t寶可夢 朱\n").unwrap();
        let find = |id: Option<&str>, name: &str| switch_game(&icons, &names, id, name);
        let g = find(Some("0100A3D008C5C800"), "whatever").unwrap();
        assert_eq!(g.icon(Region::Japan).as_deref(), Some("https://img-eshop.cdn.nintendo.net/i/jp.jpg"));
        assert_eq!(g.icon(Region::Asia), None);
        assert_eq!(g.name(Region::Asia).as_deref(), Some("寶可夢 朱"));
        assert_eq!(find(None, "Pokemon Scarlet"), Some(g.clone()));
        assert_eq!(find(None, "ポケットモンスター スカーレット"), Some(g));
        assert_eq!(find(None, "Pokemon Violet"), None);
        assert_eq!(find(Some("0100000000020000"), ""), None);
        // The same icon everywhere, but not the same name.
        let g = find(None, "スーパーマリオ オデッセイ").unwrap();
        assert_eq!(g.name(Region::Europe).as_deref(), Some("Super Mario Odyssey™"));
        assert_eq!(g.icon(Region::Japan), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn finds_the_name_in_another_region() {
        let dir = std::env::temp_dir().join(format!("presence5-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let list = dir.join("list.txt");
        std::fs::write(&list, "SLPS25050 ファイナルファンタジーⅩ\tFinal Fantasy X\nSLUS20312 Final Fantasy X\nSLPM66213 バイオハザード4\tBioHazard 4\nSLUS21134 Resident Evil 4\nSLPM00001 ラムネ\tRamune\n").unwrap();
        let t = |id: &str, r| listed_title(&list, id, r);
        assert_eq!(t("SLUS20312", Region::Japan).as_deref(), Some("ファイナルファンタジーⅩ"));
        assert_eq!(t("SLPS25050", Region::Usa).as_deref(), Some("Final Fantasy X"));
        assert_eq!(t("SLPM66213", Region::Usa).as_deref(), Some("Resident Evil 4"));
        assert_eq!(t("SLUS21134", Region::Japan).as_deref(), Some("バイオハザード4"));
        assert_eq!(western_series("BioHazard 5 Alternative Edition"), "Resident Evil 5 Alternative Edition");
        // Only sold in Japan: its English name.
        assert_eq!(t("SLPM00001", Region::Europe).as_deref(), Some("Ramune"));
        assert_eq!(t("SLUS20312", Region::Asia), None);
        assert!(!differ("Army of TWO™", "Army of Two") && differ("Biohazard 5", "Resident Evil 5"));
        assert!(is_latin("Final Fantasy Ⅹ") && is_latin("Pokémon") && !is_latin("ラムネ") && is_japanese("ラムネ") && !is_japanese("Ramune"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_pcsx2s_index() {
        let yaml = "# comment\nSLPS-25050:\n  name: \"ファイナルファンタジーⅩ\"\n  name-sort: \"x\"\n  name-en: \"Final Fantasy X\"\n  region: \"NTSC-J\"\nSLUS-20312:\n  name: \"Final Fantasy X\"\n  gameFixes:\n    - A\n";
        assert_eq!(ps2_names(yaml), "SLPS25050 ファイナルファンタジーⅩ\tFinal Fantasy X\nSLUS20312 Final Fantasy X\n");
    }
}
