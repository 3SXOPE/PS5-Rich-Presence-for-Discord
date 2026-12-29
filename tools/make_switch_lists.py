#!/usr/bin/env python3
"""Makes lists/switch-icons.txt and lists/switch-names.txt: each Switch game's
eShop icon and name by region, for the games where they aren't the same everywhere.

  python3 tools/make_switch_lists.py            download titledb and write the lists
  python3 tools/make_switch_lists.py <folder>   use <folder>/US.en.json etc. instead

From https://github.com/blawar/titledb, whose files are about 95 MB a country;
the app only downloads these lists. One game a line, tab-separated:

  switch-icons.txt   program ID, English name, Japanese name, then the icon for USA, Europe, Japan, Asia
  switch-names.txt   program ID, then the name in USA, Europe, Japan, Asia (Hong Kong's, else Korea's)

An icon is the file name on Nintendo's server (https://img-eshop.cdn.nintendo.net/i/<icon>);
empty: the game isn't listed there.
"""
import json, os, re, sys, unicodedata, urllib.request

URL = "https://raw.githubusercontent.com/blawar/titledb/master/{}.json"
REGIONS = [("US.en",), ("GB.en",), ("JP.ja",), ("HK.zh", "KR.ko")]
ICON = re.compile(r"^https://img-eshop\.cdn\.nintendo\.net/i/([0-9a-f]{64}\.(?:jpg|png))$")
# A program ID is listed once for each thing sold: the game, its Switch 2
# edition, bundles with add-ons. The game itself is wanted.
NOT_THE_GAME = re.compile(r"switch.{0,3}\s*2\b|bundle|\bset\b|セット|パッケージ|付与|\+|＋|membership|体験版|\bdemo\b", re.I)


def load(name, folder):
    if folder:
        with open(os.path.join(folder, name + ".json"), encoding="utf-8") as f:
            return json.load(f)
    print("downloading", name, file=sys.stderr)
    with urllib.request.urlopen(URL.format(name), timeout=600) as r:
        return json.load(r)


def games(name, folder):
    """{program ID: (name, icon)}, the best entry for each."""
    best = {}
    for e in load(name, folder).values():
        pid, icon = (e.get("id") or "").upper(), ICON.match(e.get("iconUrl") or "")
        if not re.fullmatch(r"01[0-9A-F]{11}000", pid) or not icon:
            continue
        title = " ".join(unicodedata.normalize("NFC", e.get("name") or "").split())
        rank = (bool(e.get("isDemo")), bool(NOT_THE_GAME.search(title)), len(title), str(e.get("nsuId")))
        if pid not in best or rank < best[pid][0]:
            best[pid] = (rank, title, icon[1])
    return {pid: b[1:] for pid, b in best.items()}


def plain(name):
    """What's left of a name when signs, spaces and case don't count."""
    name = re.sub("[™®©]", "", name)
    return "".join(c for c in unicodedata.normalize("NFKD", name).lower() if c.isalnum())


def write(name, what, lines):
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lists", name)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "w", encoding="utf-8", newline="\n") as f:
        f.write(f"# Switch games' {what} by region, from github.com/blawar/titledb: made by tools/make_switch_lists.py\n")
        f.write("\n".join(lines) + "\n")
    print(name, len(lines), "games", file=sys.stderr)


def main():
    folder = sys.argv[1] if len(sys.argv) > 1 else None
    regions = []
    for files in REGIONS:
        merged = {}
        for f in files:
            for pid, g in games(f, folder).items():
                merged.setdefault(pid, g)
        regions.append(merged)
    icon_lines, name_lines = [], []
    for pid in sorted(set().union(*regions)):
        names, icons = zip(*(r.get(pid, ("", "")) for r in regions))
        if len({i for i in icons if i}) > 1:
            icon_lines.append("\t".join([pid, names[0] or names[1], names[2], *icons]))
        if len({plain(n) for n in names if n}) > 1:
            name_lines.append("\t".join([pid, *names]))
    write("switch-icons.txt", "eShop icons", icon_lines)
    write("switch-names.txt", "names", name_lines)


main()
