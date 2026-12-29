#!/usr/bin/env python3
"""Makes lists/switch-icons.txt: the eShop icon of each Switch game by region,
for the games whose icon isn't the same everywhere.

  python3 tools/make_switch_icons.py            download titledb and write the list
  python3 tools/make_switch_icons.py <folder>   use <folder>/US.en.json etc. instead

From https://github.com/blawar/titledb, whose files are about 95 MB a country;
the app only downloads this list. One game a line, tab-separated:

  program ID, English name, Japanese name, then the icon for USA, Europe, Japan, Asia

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


def main():
    folder = sys.argv[1] if len(sys.argv) > 1 else None
    regions = []
    for files in REGIONS:
        merged = {}
        for f in files:
            for pid, g in games(f, folder).items():
                merged.setdefault(pid, g)
        regions.append(merged)
    lines = []
    for pid in sorted(set().union(*regions)):
        icons = [r.get(pid, ("", ""))[1] for r in regions]
        if len({i for i in icons if i}) < 2:
            continue  # the same everywhere
        english = regions[0].get(pid, regions[1].get(pid, ("", "")))[0]
        lines.append("\t".join([pid, english, regions[2].get(pid, ("", ""))[0], *icons]))
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lists", "switch-icons.txt")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "w", encoding="utf-8", newline="\n") as f:
        f.write("# Switch games' eShop icons by region, from github.com/blawar/titledb: made by tools/make_switch_icons.py\n")
        f.write("\n".join(lines) + "\n")
    print(len(lines), "games", file=sys.stderr)


main()
