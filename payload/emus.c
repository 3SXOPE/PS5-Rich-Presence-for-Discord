// What PS5SX3 and PS5SXP are playing, read from the logs they write
// themselves (see emus.h). As with ProsperoEden (eden.c), only the part of a
// log added since the last look is read.

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <sys/stat.h>

#include "emus.h"

// ---------------------------------------------------------------------------
// Following a log

// The first look at a log starts this far from its end: PS5SX3 adds to the
// same boot.log at every start, and only the current run matters.
#define FIRST_LOOK (512L * 1024)

typedef void (*line_fn)(const char* line);

// snprintf that says whether it all fitted: a cut-off path is no path.
static bool fmt(char* out, size_t size, const char* format, ...) {
    va_list args;
    va_start(args, format);
    int n = vsnprintf(out, size, format, args);
    va_end(args);
    return n >= 0 && (size_t)n < size;
}

typedef struct {
    char path[512];
    ino_t ino;
    long offset;        // how much of the log has been read
    bool skip_partial;  // started mid-file: the first line is cut
    char carry[1024];   // an unfinished last line
    size_t carry_len;
} follower;

// Reads what was added to `path` since last time, line by line. `reset` is
// called when the log is a new file or started again. False without a log.
static bool follow(follower* f, const char* path, line_fn take, void (*reset)(void)) {
    struct stat st;
    if (path == NULL || stat(path, &st) != 0) {
        return false;
    }
    // Another file, a new file under the same name, or one started from empty.
    if (strcmp(path, f->path) != 0 || st.st_ino != f->ino || st.st_size < f->offset) {
        memset(f, 0, sizeof(*f));
        fmt(f->path, sizeof(f->path), "%s", path);
        f->ino = st.st_ino;
        if (st.st_size > FIRST_LOOK) {
            f->offset = st.st_size - FIRST_LOOK;
            f->skip_partial = true;
        }
        reset();
    }
    if (st.st_size == f->offset) {
        return true;
    }
    FILE* file = fopen(path, "rb");
    if (file == NULL) {
        return false;
    }
    fseek(file, f->offset, SEEK_SET);
    static char buf[16384];
    size_t n;
    long budget = 8L * 1024 * 1024;  // per call; the rest is read next time
    while (budget > 0 && (n = fread(buf, 1, sizeof(buf), file)) > 0) {
        budget -= (long)n;
        f->offset += (long)n;
        for (size_t i = 0; i < n; i++) {
            char c = buf[i];
            if (c == '\n') {
                f->carry[f->carry_len] = '\0';
                if (f->skip_partial) {
                    f->skip_partial = false;
                } else {
                    take(f->carry);
                }
                f->carry_len = 0;
            } else if (c != '\r' && f->carry_len + 1 < sizeof(f->carry)) {
                f->carry[f->carry_len++] = c;
            }
        }
    }
    fclose(file);
    return true;
}

static bool starts_with(const char* s, const char* prefix) {
    return strncmp(s, prefix, strlen(prefix)) == 0;
}

static bool ends_with_nocase(const char* s, const char* suffix) {
    size_t a = strlen(s), b = strlen(suffix);
    return a >= b && strcasecmp(s + a - b, suffix) == 0;
}

// A one-line value for the reply: no line breaks.
static void put(char* out, size_t out_size, size_t* at, const char* key, const char* value) {
    if (value == NULL || value[0] == '\0' || *at >= out_size) {
        return;
    }
    int n = snprintf(out + *at, out_size - *at, "%s %s\n", key, value);
    if (n > 0) {
        *at += (size_t)n;
    }
}

// ---------------------------------------------------------------------------
// PS5SX3

#define SX3_TITLE "/data/homebrew/PPSA99303"

// One text of a game's PARAM.SFO, such as "TITLE": the name the PS3 shows.
// False if there is none.
static bool sfo_text(const char* path, const char* name, char* out, size_t out_size) {
    size_t name_size = strlen(name) + 1;
    FILE* f = fopen(path, "rb");
    if (f == NULL) {
        return false;
    }
    static unsigned char sfo[65536];
    size_t n = fread(sfo, 1, sizeof(sfo), f);
    fclose(f);
    if (n < 20 || memcmp(sfo, "\0PSF", 4) != 0) {
        return false;
    }
    #define LE32(p) ((uint32_t)(p)[0] | (uint32_t)(p)[1] << 8 | (uint32_t)(p)[2] << 16 | (uint32_t)(p)[3] << 24)
    #define LE16(p) ((uint32_t)(p)[0] | (uint32_t)(p)[1] << 8)
    uint32_t keys = LE32(sfo + 8), data = LE32(sfo + 12), count = LE32(sfo + 16);
    for (uint32_t i = 0; i < count && 20 + (size_t)i * 16 + 16 <= n; i++) {
        const unsigned char* e = sfo + 20 + (size_t)i * 16;
        size_t key = keys + LE16(e);
        size_t len = LE32(e + 4);
        size_t at = data + LE32(e + 12);
        if (key + name_size > n || memcmp(sfo + key, name, name_size) != 0 || at + len > n || len == 0) {
            continue;
        }
        size_t o = 0;
        for (size_t j = 0; j < len && sfo[at + j] != '\0' && o + 1 < out_size; j++) {
            unsigned char c = sfo[at + j];
            out[o++] = (c == '\n' || c == '\r') ? ' ' : (char)c;
        }
        out[o] = '\0';
        return o > 0;
    }
    #undef LE32
    #undef LE16
    return false;
}

// PS5SX3's data folder ("root"): where its logs and installed games are. It
// may have been moved to a USB drive (rpcs3-location.txt says where), or named
// in rpcs3-root.txt. The first that has a boot.log is used.
static bool sx3_root(char* out, size_t out_size) {
    char cand[4][512];
    int count = 0;
    char line[512];
    FILE* f = fopen(SX3_TITLE "/rpcs3-root.txt", "rb");
    if (f != NULL) {
        if (fgets(line, sizeof(line), f) != NULL) {
            line[strcspn(line, "\r\n")] = '\0';
            if (line[0] == '/') {
                count += fmt(cand[count], sizeof(cand[0]), "%s", line);
            }
        }
        fclose(f);
    }
    f = fopen(SX3_TITLE "/rpcs3-location.txt", "rb");
    if (f != NULL) {
        while (fgets(line, sizeof(line), f) != NULL) {
            line[strcspn(line, "\r\n")] = '\0';
            if (starts_with(line, "where=/")) {
                count += fmt(cand[count], sizeof(cand[0]), "%s", line + 6);
                break;
            }
        }
        fclose(f);
    }
    count += fmt(cand[count], sizeof(cand[0]), "%s", SX3_TITLE "/rpcs3");
    count += fmt(cand[count], sizeof(cand[0]), "%s", "/data/rpcs3");
    for (int i = 0; i < count; i++) {
        size_t len = strlen(cand[i]);
        while (len > 1 && cand[i][len - 1] == '/') {
            cand[i][--len] = '\0';
        }
        char log[600];
        struct stat st;
        if (fmt(log, sizeof(log), "%s/logs/boot.log", cand[i]) && stat(log, &st) == 0) {
            return fmt(out, out_size, "%s", cand[i]);
        }
    }
    return false;
}

static struct {
    follower f;
    char root[512];
    bool in_game;
    char booting[512];  // the last "booting the game <path>"
    char path[512];     // what the running game was booted from
    char serial[16];
    char name[256], name_ja[256], name_en[256];
    long uptime;
} sx3;

static void sx3_reset(void) {
    sx3.in_game = false;
    sx3.booting[0] = sx3.path[0] = sx3.serial[0] = sx3.name[0] = '\0';
    sx3.uptime = -1;
}

// "/dev_hdd0/..." is PS5SX3's own folder; anything else is a console path.
static bool sx3_real_path(const char* path, char* out, size_t out_size) {
    if (starts_with(path, "/dev_hdd0/") || starts_with(path, "/dev_hdd1/")) {
        return fmt(out, out_size, "%s%s", sx3.root, path);
    }
    return fmt(out, out_size, "%s", path);
}

// The game's name from its PARAM.SFO: next to what was booted, or in the
// installed copy (a PSN game, or a disc game's update) under dev_hdd0.
// The names in a PARAM.SFO: TITLE, and those for a console set to Japanese
// (TITLE_00) and English (TITLE_01), which games sold in several regions have.
static bool sx3_names(const char* path) {
    if (!sfo_text(path, "TITLE", sx3.name, sizeof(sx3.name))) {
        return false;
    }
    sfo_text(path, "TITLE_00", sx3.name_ja, sizeof(sx3.name_ja));
    sfo_text(path, "TITLE_01", sx3.name_en, sizeof(sx3.name_en));
    return true;
}

static void sx3_find_name(void) {
    char p[600], base[600];
    sx3.name[0] = sx3.name_ja[0] = sx3.name_en[0] = '\0';
    if (sx3.path[0] != '\0' && sx3_real_path(sx3.path, base, sizeof(base))) {
        size_t len = strlen(base);
        while (len > 1 && base[len - 1] == '/') {
            base[--len] = '\0';
        }
        if (ends_with_nocase(base, "/USRDIR/EBOOT.BIN")) {
            base[len - strlen("/USRDIR/EBOOT.BIN")] = '\0';
            if (fmt(p, sizeof(p), "%s/PARAM.SFO", base) && sx3_names(p)) {
                return;
            }
        } else {
            if (fmt(p, sizeof(p), "%s/PS3_GAME/PARAM.SFO", base) && sx3_names(p)) {
                return;
            }
            if (fmt(p, sizeof(p), "%s/PARAM.SFO", base) && sx3_names(p)) {
                return;
            }
        }
    }
    if (sx3.serial[0] != '\0') {
        if (fmt(p, sizeof(p), "%s/dev_hdd0/game/%s/PARAM.SFO", sx3.root, sx3.serial)) {
            sx3_names(p);
        }
    }
}

// The text of a "[RPCS3-PS5] <text> (+12.345 s)" line, without the time.
static const char* sx3_stage(const char* line, char* text, size_t text_size, long* uptime) {
    if (!starts_with(line, "[RPCS3-PS5] ")) {
        return NULL;
    }
    fmt(text, text_size, "%s", line + 12);
    char* t = strstr(text, " (+");
    *uptime = -1;
    if (t != NULL && ends_with_nocase(text, " s)")) {
        *uptime = atol(t + 3);
        *t = '\0';
    }
    return text;
}

static void sx3_take(const char* line) {
    static const char* stopped[] = {
        "the program ended after", "the person left after", "leaving was requested after",
        "time limit (", "the game hit a fatal error", "the game stopped after", NULL,
    };
    static char text[1100];
    long uptime;
    if (sx3_stage(line, text, sizeof(text), &uptime) == NULL) {
        // "[RPCS3-PS5][BOOT] <path> did not boot: ..."
        if (starts_with(line, "[RPCS3-PS5][BOOT]") && strstr(line, " did not boot: ") != NULL) {
            sx3.in_game = false;
        }
        return;
    }
    // A new start of PS5SX3 (the log goes on from the run before).
    if (starts_with(text, "logging ready: ") || starts_with(text, "filesystem ready under ")) {
        sx3_reset();
        return;
    }
    if (starts_with(text, "booting the game ")) {
        if (!fmt(sx3.booting, sizeof(sx3.booting), "%s", text + 17)) {
            sx3.booting[0] = '\0';  // too long to be of use
        }
        return;
    }
    if (starts_with(text, "booted: title ID '")) {
        const char* id = text + 18;
        size_t len = strcspn(id, "'");
        if (len >= sizeof(sx3.serial)) {
            len = sizeof(sx3.serial) - 1;
        }
        memcpy(sx3.serial, id, len);
        sx3.serial[len] = '\0';
        fmt(sx3.path, sizeof(sx3.path), "%s", sx3.booting);
        sx3.uptime = uptime;
        sx3.in_game = true;
        sx3_find_name();
        return;
    }
    for (int i = 0; stopped[i] != NULL; i++) {
        if (starts_with(text, stopped[i])) {
            sx3.in_game = false;
            return;
        }
    }
}

void sx3_info(char* out, size_t out_size) {
    size_t at = 0;
    out[0] = '\0';
    char root[512];
    bool have_log = false;
    if (sx3_root(root, sizeof(root))) {
        if (strcmp(root, sx3.root) != 0) {
            memset(&sx3, 0, sizeof(sx3));
            fmt(sx3.root, sizeof(sx3.root), "%s", root);
            sx3_reset();
        }
        char log[600];
        have_log = fmt(log, sizeof(log), "%s/logs/boot.log", root) && follow(&sx3.f, log, sx3_take, sx3_reset);
    }
    at += (size_t)snprintf(out, out_size, "STATE %s\n", !have_log ? "unknown" : sx3.in_game ? "game" : "menu");
    if (have_log && sx3.in_game) {
        put(out, out_size, &at, "SERIAL", sx3.serial);
        put(out, out_size, &at, "NAME", sx3.name);
        put(out, out_size, &at, "NAMEJA", sx3.name_ja);
        put(out, out_size, &at, "NAMEEN", sx3.name_en);
        put(out, out_size, &at, "PATH", sx3.path);
        if (sx3.uptime >= 0) {
            char n[24];
            snprintf(n, sizeof(n), "%ld", sx3.uptime);
            put(out, out_size, &at, "UPTIME", n);
        }
    }
}

// ---------------------------------------------------------------------------
// PS5SXP

#define SXP_LOG "/data/PS5SXP/boot.log"

// PS5SXP writes "[game] start: ULUS10041 : God of War: Chains of Olympus" when
// a game starts (PPSSPP's window title), and nothing when it stops. While a
// game runs, every 30 s "[main] N frames in 30 s" is followed by "[game]
// speed ..."; in the menu the first comes alone, which is how the end is seen.
static struct {
    follower f;
    bool in_game;
    bool tick_alone;   // a "[main] ... frames" line not (yet) followed by "[game] speed"
    char serial[16];
    char name[256];
    time_t seen_at;    // when the start was read
    long ticks;        // "[game] speed" lines since the start
} sxp;

static void sxp_reset(void) {
    sxp.in_game = sxp.tick_alone = false;
    sxp.serial[0] = sxp.name[0] = '\0';
    sxp.ticks = 0;
}

static void sxp_take(const char* line) {
    if (starts_with(line, "[game] speed ")) {
        if (sxp.in_game) {
            sxp.ticks++;
        }
        sxp.tick_alone = false;
        return;
    }
    if (sxp.tick_alone) {
        // The tick came alone: no game since then.
        sxp.in_game = false;
        sxp.tick_alone = false;
    }
    if (starts_with(line, "[main] ") && strstr(line, " frames in 30 s") != NULL) {
        sxp.tick_alone = sxp.in_game;
        return;
    }
    if (starts_with(line, "[game] start: ")) {
        const char* text = line + 14;
        const char* sep = strstr(text, " : ");
        sxp.serial[0] = '\0';
        // "ULUS10041 : Name": a disc ID in front; homebrew has only a name.
        if (sep != NULL && (size_t)(sep - text) < sizeof(sxp.serial) && sep - text >= 4) {
            memcpy(sxp.serial, text, (size_t)(sep - text));
            sxp.serial[sep - text] = '\0';
            text = sep + 3;
        }
        fmt(sxp.name, sizeof(sxp.name), "%s", text);
        sxp.in_game = true;
        sxp.tick_alone = false;
        sxp.seen_at = time(NULL);
        sxp.ticks = 0;
    }
}

void sxp_info(char* out, size_t out_size) {
    size_t at = 0;
    out[0] = '\0';
    bool have_log = follow(&sxp.f, SXP_LOG, sxp_take, sxp_reset);
    // A tick at the very end of what was written came without its speed line.
    bool in_game = sxp.in_game && !sxp.tick_alone;
    at += (size_t)snprintf(out, out_size, "STATE %s\n", !have_log ? "unknown" : in_game ? "game" : "menu");
    if (have_log && in_game) {
        put(out, out_size, &at, "SERIAL", sxp.serial);
        put(out, out_size, &at, "NAME", sxp.name);
        // Read as it happened, the time since it was read; read later (the
        // client started during the game), at least the 30 s ticks since.
        time_t now = time(NULL);
        long age = now >= sxp.seen_at ? (long)(now - sxp.seen_at) : 0;
        if (sxp.ticks * 30 > age) {
            age = sxp.ticks * 30;
        }
        char n[24];
        snprintf(n, sizeof(n), "%ld", age);
        put(out, out_size, &at, "AGE", n);
    }
}
