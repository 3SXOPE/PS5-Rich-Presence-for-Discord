//! Which region's box art an emulator's game is shown with.
//!
//! Each region's release of a PS2, PS3 or PSP game has its own ID (Army of Two
//! is BLUS30057 in the US, BLES00168 in Europe, BLJM60069 in Japan), and covers
//! are kept by ID. So the cover of another region is found by looking up the
//! game's name in a list of names by ID, and then the IDs of that region with
//! the same name. A game released there under another name isn't found; it
//! keeps its own cover.
//!
//! A Switch game has the same program ID everywhere, but its eShop icon can
//! differ; lists/switch-icons.txt in the project has those by region.

use crate::emus::{find_line, ListFile};
use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::path::Path;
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

/// Not the game's own box: tried last.
fn is_extra(name: &str) -> bool {
    let n = name.to_lowercase();
    ["[demo", "(demo", "trial", "[beta", "(beta", "taikenban"].iter().any(|w| n.contains(w))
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

/// Made by tools/make_switch_icons.py from github.com/blawar/titledb.
const SWITCH_ICONS: &str = "https://raw.githubusercontent.com/3SXOPE/PS5-Rich-Presence-for-Discord/main/lists/switch-icons.txt";
/// In the list's first line.
const NINTENDO_MARK: &str = "blawar/titledb";
const NINTENDO_CDN: &str = "https://img-eshop.cdn.nintendo.net/i/";

/// A Switch game whose icon isn't the same in every region.
#[derive(Debug, Clone, PartialEq)]
pub struct SwitchGame {
    pub program_id: String,
    /// USA, Europe, Japan, Asia; empty where the game isn't sold.
    icons: [String; 4],
}

impl SwitchGame {
    fn parse(line: &str) -> Option<Self> {
        let f: Vec<&str> = line.trim_end_matches(['\r', '\n']).split('\t').collect();
        let [id, _, _, icons @ ..] = f.as_slice() else { return None };
        let icons: [&str; 4] = icons.try_into().ok()?;
        // They become part of an address.
        let fine = |i: &&str| i.chars().all(|c| c.is_ascii_alphanumeric() || c == '.');
        (is_program_id(id) && icons.iter().all(fine))
            .then(|| SwitchGame { program_id: id.to_string(), icons: icons.map(String::from) })
    }

    pub fn icon(&self, region: Region) -> Option<String> {
        let icon = &self.icons[region as usize];
        (!icon.is_empty()).then(|| format!("{NINTENDO_CDN}{icon}"))
    }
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

fn switch_game(list: &Path, program_id: Option<&str>, name: &str) -> Option<SwitchGame> {
    if let Some(id) = program_id.and_then(base_program_id) {
        return find_line(list, |l| l.starts_with(&id).then(|| SwitchGame::parse(l)).flatten());
    }
    let name = same_name(name);
    if name.is_empty() {
        return None;
    }
    find_line(list, |l| {
        let mut f = l.split('\t').skip(1);
        let hit = f.next().is_some_and(|n| same_name(n) == name) || f.next().is_some_and(|n| same_name(n) == name);
        hit.then(|| SwitchGame::parse(l)).flatten()
    })
}

pub struct RegionLists {
    ps2: ListFile,
    switch: ListFile,
}

impl RegionLists {
    pub fn new() -> Self {
        RegionLists {
            ps2: ListFile::converted(PS2_INDEX, "ps2-names.txt", "the list of PS2 names", |t| t.contains("SLUS-20312:"), ps2_names),
            switch: ListFile::new(SWITCH_ICONS, "switch-icons.txt", "the list of Switch icons by region", |t| t.contains(NINTENDO_MARK)),
        }
    }

    /// The same PS2 game's serials ("SLES-50494") in another region. None when
    /// the list couldn't be had (offline).
    pub fn ps2(&mut self, id: &str, wanted: Region) -> Option<Vec<String>> {
        let list = self.ps2.path()?;
        Some(siblings(&list, id, wanted).into_iter().map(|i| format!("{}-{}", &i[..4], &i[4..])).collect())
    }

    /// A Switch game by its program ID, else its name, if its icon differs by
    /// region. Err: the list couldn't be had (offline).
    pub fn switch(&mut self, program_id: Option<&str>, name: &str) -> Result<Option<SwitchGame>, ()> {
        let list = self.switch.path().ok_or(())?;
        Ok(switch_game(&list, program_id, name))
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
    fn finds_a_switch_games_icons() {
        let dir = std::env::temp_dir().join(format!("presence5-switch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let list = dir.join("list.txt");
        std::fs::write(&list, "# from github.com/blawar/titledb\n0100A3D008C5C000\tPokémon™ Scarlet\tポケットモンスター スカーレット\tus.jpg\tus.jpg\tjp.jpg\t\n0100000000010000\tBad\t\t../x\t\t\t\n").unwrap();
        let g = switch_game(&list, Some("0100A3D008C5C800"), "whatever").unwrap();
        assert_eq!(g.icon(Region::Japan).as_deref(), Some("https://img-eshop.cdn.nintendo.net/i/jp.jpg"));
        assert_eq!(g.icon(Region::Asia), None);
        assert_eq!(switch_game(&list, None, "Pokemon Scarlet"), Some(g.clone()));
        assert_eq!(switch_game(&list, None, "ポケットモンスター スカーレット"), Some(g));
        assert_eq!(switch_game(&list, None, "Pokemon Violet"), None);
        assert_eq!(switch_game(&list, Some("0100000000010000"), ""), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_pcsx2s_index() {
        let yaml = "# comment\nSLPS-25050:\n  name: \"ファイナルファンタジーⅩ\"\n  name-sort: \"x\"\n  name-en: \"Final Fantasy X\"\n  region: \"NTSC-J\"\nSLUS-20312:\n  name: \"Final Fantasy X\"\n  gameFixes:\n    - A\n";
        assert_eq!(ps2_names(yaml), "SLPS25050 ファイナルファンタジーⅩ\tFinal Fantasy X\nSLUS20312 Final Fantasy X\n");
    }
}
