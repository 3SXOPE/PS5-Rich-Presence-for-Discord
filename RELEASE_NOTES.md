# PS5 Rich Presence v1.0.5

**PS3 and PSP games now show on Discord.** Sword's new emulators, [PS5SX3](https://github.com/Swordpdf/PS5SX3) (PS3) and [PS5SXP](https://github.com/Swordpdf/PS5SXP) (PSP), get the same cards as PS5SX2: the game's name, *Playing on PlayStation 5*, *PS3 · PS5SX3* or *PSP · PS5SXP* under it, and the game's cover with the emulator's icon in the corner. There's a new `ps5-rich-presence.elf` for this, so send the new one to your console.

## New

- **PS3 games in PS5SX3.** The game's name comes from its own PARAM.SFO (or, for a disc image, from a list of about 17,000 titles by game ID, then the image's file name), and the timer starts when the game booted. Games started from PS5SX3's home-screen tiles count too.
- **PSP games in PS5SXP.** The game's name and disc ID come from PS5SXP, and the cover is the same one PS5SXP shows on its shelf, from the LaunchBox Games Database.
- **The emulators' libraries:** *PS5SX3 / Browsing the PS3 library* and *PS5SXP / Browsing the PSP library* while you pick a game.
- **Box art from another region.** For PS2, PS3, PSP and Switch games in emulators, pick whose cover is shown: USA, Europe, Japan or Asia.
  - For all games: **Cover region** in the settings (or `--cover-region japan`).
  - For one game: **Cover region** under the card while it's open (or `--game-region BLUS30057=japan`). This wins over the setting for all games.
  - A game with no cover in that region keeps its own.
- **Names from another region.** **Title region**, next to it, does the same for the game's name: show a Japanese copy with its English name, or the other way round. For all games or just one (`--title-region usa`, `--game-title SLPS-25050=usa`). The game is found by its ID, so it doesn't matter which language the console reports.
  - **Japan** shows the name in Japanese letters, also for western games: *Dead Island* is *デッドアイランド*. About 11,000 names come from Japan's [Media Arts Database](https://github.com/mediaarts-db/dataset); others are looked up on Wikipedia.
  - A game whose name there isn't known keeps its own.

Until now PS5SX3 showed as an app (*PS5SX3 / Browsing on PlayStation 5*) whatever you were playing.

## How it works

Neither emulator has a settings page to ask (as PS5SX2 has), so the payload reads which game is running from the log each one writes, reading only what was added since the last look:

- **PS5SX3:** `logs/boot.log` in its data folder, also when you moved it to a USB drive.
- **PS5SXP:** `/data/PS5SXP/boot.log`. PS5SXP doesn't log when a game ends, so going back to its shelf shows on Discord within about 30 seconds.

PS3 covers are found by the game's ID in [aldostools' collection](https://github.com/aldostools/Resources) of about 10,000 covers, which also has icons for PSP games PS5SXP's list misses. Anything else is looked up by name on SteamGridDB (with a key) and Wikipedia. As with PS2 games, Discord's game list isn't used, so a PS3 game can't get its PS5 remake's icon.

With an older payload, the emulators still show as apps, as before.

## Upgrading

1. **Quit the running app** (tray icon › **Quit**).
2. **Send the new `ps5-rich-presence.elf`** to your console.
3. **Open the new app.** Your settings carry over.

## Files

| File | What it is |
| --- | --- |
| `ps5-rich-presence.elf` | The payload, for the PS5 (new in this version) |
| `ps5-rich-presence-linux` | The Linux app |
| `ps5-rich-presence-linux-cli` | The Linux command-line version |
| `ps5-rich-presence-windows.exe` | The Windows app |
| `ps5-rich-presence-cli.exe` | The Windows command-line version |
| Source code (zip / tar.gz) | The full code for this version |

If Windows shows "Windows protected your PC", click **More info › Run anyway**. It appears because the program isn't signed.

For earlier changes, see the [v1.0.4](https://github.com/3SXOPE/PS5-Rich-Presence-for-Discord/releases/tag/v1.0.4) and [v1.0.3](https://github.com/3SXOPE/PS5-Rich-Presence-for-Discord/releases/tag/v1.0.3) releases.

## Credits

Based on [presence5](https://github.com/AmineWallah/presence5) by AmineWallah. Changes by 3SXOPE, built with help from [Claude](https://claude.ai) by Anthropic. PS5SX2, PS5SX3 and PS5SXP are by Sword. The full list is in the [README](https://github.com/3SXOPE/PS5-Rich-Presence-for-Discord#credits).
