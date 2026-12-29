#pragma once
#include <stddef.h>

// PS5SX3 (the PS3 emulator, PPSA99303) and PS5SXP (the PSP emulator,
// PPSA99403) run every game inside their own title, so the console can only
// say which emulator is open. Their own logs say which game is running.
//
// SX3 command, from PS5SX3's logs/boot.log (and the game's PARAM.SFO):
//   STATE game | menu | unknown
//   SERIAL <PS3 title ID>      e.g. BLUS30443
//   NAME <the game's name>     from its PARAM.SFO, when it can be read
//   NAMEJA, NAMEEN <...>       its Japanese and English names, when PARAM.SFO has them
//   PATH <what was booted>     the disc image or folder, for a name without PARAM.SFO
//   UPTIME <seconds>           PS5SX3's run time when the game booted
//
// SXP command, from PS5SXP's boot.log:
//   STATE game | menu | unknown
//   SERIAL <PSP disc ID>       e.g. ULUS10041
//   NAME <the game's name>
//   AGE <seconds>              since the game started
void sx3_info(char* out, size_t out_size);
void sxp_info(char* out, size_t out_size);
