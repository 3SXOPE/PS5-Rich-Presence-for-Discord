#!/usr/bin/env python3
"""Makes lists/japanese-names.txt: Japanese names by game ID, for PS2, PS3, PSP
and Switch games, where the other lists only have one in Latin letters.

  python3 tools/make_japanese_names.py <madb> <titleid.txt> <ps2-names.txt>

<madb>           the folder with metadata_gm-item_gm301_*.json and metadata_gm-col_gm306_*.json, from
                 https://github.com/mediaarts-db/dataset (data/json-ld/, unzipped)
<titleid.txt>    https://github.com/aldostools/Resources
<ps2-names.txt>  as the app writes it to its cache folder, from PCSX2's game index
Switch games are taken from lists/switch-names.txt.

One game a line: "BLUS30790 デッドアイランド". In order of preference, a name is

1. that of the Japanese release with this ID, or with the same English name;
2. the Japanese name listed for the work with that English name;
3. for a title that is in Latin letters in Japan too ("GOD OF WAR III"), its
   reading in katakana. The database has readings as romaji without long vowels
   ("Goddo obu uo"), so each word is looked up in all entries that have both.
"""
import collections, glob, json, os, re, sys, unicodedata

JAPANESE = re.compile("[ぁ-ヺ一-鿿]")
KATAKANA_WORD = re.compile("^[ァ-ヺー・]+$")
GAME_ID = re.compile(r"(?i)(?<![a-z])((?:bl|bc)j[a-z]|np[jh][a-z]|ulj[a-z]|ucj[a-z]|slp[sm]|scps)[-_ ]?(\d{5})")
ROMAN = {"ii": "2", "iii": "3", "iv": "4"}
# How letters are read: "enu bi ei" is NBA, which is written NBA in Japan too.
LETTERS = set("ei bi shi di efu ji eichi ai jei kei eru emu enu o pi kyu aru esu ti yu bui daburyu ekkusu wai zetto".split())


def load(folder, name):
    out = []
    for path in sorted(glob.glob(os.path.join(folder, "**", name + "*.json"), recursive=True)):
        with open(path, encoding="utf-8") as f:
            out += json.load(f, strict=False)["@graph"]
    return out


def same(name):
    """As same_name() in rust/src/regions.rs."""
    name = re.sub("[™®©]", " ", name)
    name = re.sub(r"\[[^\]]*\]|\([^)]*\)", " ", name)
    name = unicodedata.normalize("NFKD", name.replace("&", " and ")).replace("'", "").replace("’", "")
    name = "".join(c for c in name if not unicodedata.combining(c)).lower()
    words = "".join(c if c.isalnum() else " " for c in name).split()
    if len(words) > 1 and words[0] == "the":
        words = words[1:]
    words = [ROMAN.get(w, w) if i else w for i, w in enumerate(words)]
    name = " " + " ".join(words) + " "
    for a, b in ((" biohazard ", " resident evil "), (" rockman ", " mega man "), (" megaman ", " mega man ")):
        name = name.replace(a, b)
    return name.strip()


def clean(name):
    name = " ".join(unicodedata.normalize("NFC", name).split())
    # Editions and platforms in brackets at the end: "(初回限定版)", "[PS3]".
    while True:
        short = re.sub(r"\s*(\([^()]*\)|（[^（）]*）|\[[^\[\]]*\]|【[^【】]*】)$", "", name).strip()
        if short == name or not short:
            return name
        name = short


def names(entry):
    """(names, readings in kana, readings in romaji, English names)"""
    plain, kana, latin, english = [], [], [], []
    for key in ("name", "variantTitle", "alternateName"):
        values = entry.get(key) or []
        for v in values if isinstance(values, list) else [values]:
            if isinstance(v, str):
                # Other titles are several in one: "FINAL FANTASY XIII,ファイナルファンタジー XIII".
                plain += [v] if key == "name" else re.split("[,，]", v)
            elif v.get("@value"):
                {"ja-hrkt": kana, "ja-latn": latin, "en": english}.get(str(v.get("@language")).lower(), plain).append(v["@value"])
    return plain, kana, latin, english


class Readings:
    """Romaji words to kana, as the entries that have both spell them."""

    def __init__(self, packages):
        self.words = collections.defaultdict(collections.Counter)
        for p in packages:
            for r, k in self.loanwords(p):
                self.words[r][k] += 1

    @staticmethod
    def loanwords(entry):
        """The pairs whose word is written in katakana in the name itself.
        "taido" is also how 胎動 is read; that says nothing about "tide"."""
        written = "".join(unicodedata.normalize("NFKC", "".join(names(entry)[0])).split())
        return [(r, k) for r, k in Readings.pairs(entry) if not JAPANESE.search(k) or k in written]

    @staticmethod
    def pairs(entry):
        _, kana, latin, _ = names(entry)
        if not kana or not latin:
            return []
        k = unicodedata.normalize("NFKC", kana[0]).split()
        r = unicodedata.normalize("NFKC", latin[0]).lower().split()
        return list(zip(r, k)) if len(r) == len(k) else []

    def katakana(self, romaji, without=()):
        words = unicodedata.normalize("NFKC", romaji).lower().split()
        out = []
        for w in words:
            if re.fullmatch(r"[\d.]+", w):
                out.append(w)
                continue
            if w in LETTERS:
                return None
            seen = self.words[w].copy() if w in self.words else collections.Counter()
            for r, k in without:
                if r == w:
                    seen[k] -= 1
            # "asu" is Earth in some titles and Us in others: no telling which.
            english = collections.Counter()
            for k, n in seen.items():
                if re.fullmatch("[A-Za-z]+", k) and k.lower() != w:
                    english[k.lower()[:3]] += n
            if sum(n > 1 for n in english.values()) > 1:
                return None
            seen = [(k, n) for k, n in seen.most_common() if KATAKANA_WORD.match(k) and n > 0]
            # Sure enough: most entries agree.
            if not seen or seen[0][1] < 0.8 * sum(n for _, n in seen):
                return None
            out.append(seen[0][0])
        return " ".join(out) if any(KATAKANA_WORD.match(w) for w in out) else None


def japanese(entry, readings=None):
    """The entry's name with Japanese letters, else its reading; or None."""
    plain, kana, latin, _ = names(entry)
    for n in plain:
        if JAPANESE.search(n):
            return clean(n)
    for n in kana:
        if JAPANESE.search(n) and not re.search("[A-Za-z]{2}", n):
            return clean(n)
    if readings and latin:
        return readings.katakana(latin[0])
    return None


def check(packages, readings):
    """How often a reading put together from romaji is the one in the entry."""
    right = wrong = none = 0
    for p in packages:
        _, kana, latin, _ = names(p)
        # Names in katakana only, like those the readings are for.
        if not kana or not latin or not re.fullmatch(r"[ァ-ヺー・\s]+", names(p)[0][0]) or not re.fullmatch(r"[ァ-ヺー\s]+", kana[0]):
            continue
        made = readings.katakana(latin[0], Readings.loanwords(p))
        if made is None:
            none += 1
        elif made.replace(" ", "") == re.sub(r"\s", "", kana[0]):
            right += 1
        else:
            wrong += 1
    print(f"readings: {right} right, {wrong} wrong, {none} left in Latin letters", file=sys.stderr)


def main():
    madb, titles, ps2 = sys.argv[1:4]
    here = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lists")
    packages, works = load(madb, "metadata_gm-item_gm301"), load(madb, "metadata_gm-col_gm306")
    readings = Readings(packages)
    check(packages, readings)

    games = {}  # ID: its names in the other lists
    for path in (titles, ps2):
        with open(path, encoding="utf-8") as f:
            for line in f:
                m = re.match(r"([A-Z]{4}\d{5}) (.+)", line.rstrip())
                if m:
                    games[m[1]] = m[2].split("\t")
    with open(os.path.join(here, "switch-names.txt"), encoding="utf-8") as f:
        for line in f:
            pid, *n = line.rstrip("\n").split("\t")
            if len(n) == 4 and not JAPANESE.search(n[2]):
                games[pid] = [x for x in n[:3] if x]

    by_id, by_name, by_reading = {}, {}, {}
    for w in works:
        name = japanese(w)
        if name:
            for e in names(w)[3]:
                by_name.setdefault(same(e), name)
    for p in packages:
        name, reading = japanese(p), None
        if name is None:
            reading = japanese(p, readings)
        for a, b in GAME_ID.findall(str(p.get("source")) + " " + str(p.get("productID"))):
            if name:
                by_id.setdefault(a.upper() + b, name)
        plain = [n for n in names(p)[0] if not JAPANESE.search(n)]
        for n in plain:
            if name:
                by_name.setdefault(same(n), name)
            elif reading:
                by_reading.setdefault(same(n), reading)
    # The same English name as a Japanese release whose name is known.
    for i, n in sorted(games.items(), key=lambda g: ("[" in g[1][0] or "(" in g[1][0], g[0])):
        if i in by_id:
            for x in n:
                if not JAPANESE.search(x):
                    by_id.setdefault("=" + same(x), by_id[i])

    out, how = [], collections.Counter()
    for i in by_id:
        if i[0] != "=":
            games.setdefault(i, [""])
    for i, n in sorted(games.items()):
        if JAPANESE.search(n[0]):
            continue
        keys = [k for k in map(same, n) if k]
        for what, name in (
            ("this ID", by_id.get(i)),
            ("its Japanese release", next((by_id["=" + k] for k in keys if "=" + k in by_id), None)),
            ("the work", next((by_name[k] for k in keys if k in by_name), None)),
            ("a reading", next((by_reading[k] for k in keys if k in by_reading), None)),
        ):
            if name:
                out.append(f"{i} {name}")
                how[what] += 1
                break
        else:
            how["none"] += 1
    with open(os.path.join(here, "japanese-names.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write("# Japanese names by game ID, made by tools/make_japanese_names.py. Edited from the Media Arts Database\n")
        f.write("# dataset (メディア芸術データベースデータセット, free to reuse): github.com/mediaarts-db/dataset\n")
        f.write("\n".join(out) + "\n")
    print(len(out), "games:", dict(how), file=sys.stderr)


if __name__ == "__main__":
    main()
