/*
 * 画面の構成を問う関数 (GetDisplayConfigBufferSizes・QueryDisplayConfig・DisplayConfigGetDeviceInfo)。機械ごとに違う値
 * (アダプターの LUID、出力の型、周波数の数) は書かず、戻り値と数と、画面の大きさ・装置名との関係を書く。
 */
#include "winlog.h"

typedef unsigned int UINT32;
typedef struct {
    DWORD low;
    LONG high;
} LUID;
typedef struct {
    LUID adapter;
    UINT32 id;
    UINT32 mode;
    UINT32 status;
} SourcePath;
typedef struct {
    LUID adapter;
    UINT32 id;
    UINT32 mode;
    UINT32 technology;
    UINT32 rotation;
    UINT32 scaling;
    UINT32 numerator;
    UINT32 denominator;
    UINT32 ordering;
    BOOL available;
    UINT32 status;
} TargetPath;
typedef struct {
    SourcePath source;
    TargetPath target;
    UINT32 flags;
} PathInfo;
typedef struct {
    UINT32 type;
    UINT32 id;
    LUID adapter;
    UINT32 words[12];
} ModeInfo;
typedef struct {
    UINT32 type;
    UINT32 size;
    LUID adapter;
    UINT32 id;
} Header;
typedef struct {
    Header header;
    unsigned short name[32];
} SourceName;

IMPORT LONG WINAPI GetDisplayConfigBufferSizes(UINT32 flags, UINT32 *paths, UINT32 *modes);
IMPORT LONG WINAPI QueryDisplayConfig(UINT32 flags, UINT32 *paths, PathInfo *path, UINT32 *modes, ModeInfo *mode, UINT32 *topology);
IMPORT LONG WINAPI DisplayConfigGetDeviceInfo(Header *header);
IMPORT int WINAPI GetSystemMetrics(int index);

static PathInfo path[8];
static ModeInfo mode[16];

static void sizes(const char *name, UINT32 flags) {
    UINT32 paths = 0x77, modes = 0x77;
    LONG answer;
    SetLastError(1234);
    answer = GetDisplayConfigBufferSizes(flags, &paths, &modes);
    put(name);
    put_value(" answer", (DWORD)answer);
    put_value(" paths", paths);
    put_value(" modes", modes);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void query(const char *name, UINT32 flags, UINT32 paths, UINT32 modes, UINT32 *topology) {
    UINT32 np = paths, nm = modes;
    LONG answer;
    SetLastError(1234);
    answer = QueryDisplayConfig(flags, &np, path, &nm, mode, topology);
    put(name);
    put_value(" answer", (DWORD)answer);
    put_value(" paths", np);
    put_value(" modes", nm);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void shown(void) {
    DWORD width = (DWORD)GetSystemMetrics(0), height = (DWORD)GetSystemMetrics(1);
    SourcePath *source = &path[0].source;
    TargetPath *target = &path[0].target;
    UINT32 index;
    put_value("path.flags", path[0].flags);
    put_value(" source.id", source->id);
    put_value(" source.mode", source->mode);
    put_value(" source.status", source->status);
    put("\r\n");
    put_value("target.mode", target->mode);
    put_value(" rotation", target->rotation);
    put_value(" scaling", target->scaling);
    put_value(" available", (DWORD)target->available);
    put_value(" rate", target->numerator != 0 && target->denominator != 0);
    put_value(" status", target->status & 1);
    put_value(" adapter", source->adapter.low == target->adapter.low && source->adapter.high == target->adapter.high);
    put("\r\n");
    for (index = 0; index < 2; index++) {
        put_value("mode.type", mode[index].type);
        put_value(" id.source", mode[index].id == source->id);
        put_value(" id.target", mode[index].id == target->id);
        put_value(" adapter", mode[index].adapter.low == source->adapter.low);
        if (mode[index].type == 1) {
            /* 元の画素: 幅、高さ、画素の形、位置。 */
            put_value(" width", mode[index].words[0] == width);
            put_value(" height", mode[index].words[1] == height);
            put_value(" format", mode[index].words[2]);
            put_value(" x", mode[index].words[3]);
            put_value(" y", mode[index].words[4]);
        } else {
            /* 信号: 画素の速さ (2 語)、水平と垂直の周波数 (4 語)、有効の大きさ、全体の大きさ、規格、走査。 */
            put_value(" active.width", mode[index].words[6] == width);
            put_value(" active.height", mode[index].words[7] == height);
            put_value(" total", mode[index].words[8] >= width && mode[index].words[9] >= height);
            put_value(" vsync", mode[index].words[4] == target->numerator && mode[index].words[5] == target->denominator);
        }
        put("\r\n");
    }
}

static void source_name(void) {
    SourceName name;
    LONG answer;
    char narrow[40];
    int index;
    for (index = 0; index < 32; index++) {
        name.name[index] = 0;
    }
    name.header.type = 1;
    name.header.size = sizeof name;
    name.header.adapter = path[0].source.adapter;
    name.header.id = path[0].source.id;
    SetLastError(1234);
    answer = DisplayConfigGetDeviceInfo(&name.header);
    for (index = 0; index < 32 && name.name[index] != 0; index++) {
        narrow[index] = (char)name.name[index];
    }
    narrow[index] = 0;
    put_value("source.name answer", (DWORD)answer);
    put(" name=");
    put(narrow);
    put_value(" error", GetLastError());
    put("\r\n");
    name.header.size = sizeof name - 1;
    put_value("source.name.short answer", (DWORD)DisplayConfigGetDeviceInfo(&name.header));
    put("\r\n");
    name.header.size = sizeof name;
    name.header.id = 0x777;
    put_value("source.name.unknown answer", (DWORD)DisplayConfigGetDeviceInfo(&name.header));
    put("\r\n");
    name.header.type = 0x777;
    put_value("type.unknown answer", (DWORD)DisplayConfigGetDeviceInfo(&name.header));
    put("\r\n");
}

static UINT32 raw[128];

static void paint(void) {
    int index;
    for (index = 0; index < 128; index++) {
        raw[index] = 0x5a5a5a5au;
    }
}

static void words(const char *name, const UINT32 *from, int count) {
    int index;
    put(name);
    for (index = 0; index < count; index++) {
        put_value(" ", from[index]);
    }
    put("\r\n");
}

/* アダプターの LUID の語 (起動ごとに違う) を除いた、経路の語。 */
static void steady(const char *name) {
    const UINT32 *from = (const UINT32 *)path;
    int index;
    put(name);
    for (index = 2; index < 18; index++) {
        if (index != 5 && index != 6) {
            put_value(" ", from[index]);
        }
    }
    put("\r\n");
}

/* 入れ物の中の UTF-16 の文字列。 */
static void text(const char *name, const UINT32 *from, int room) {
    const unsigned short *units = (const unsigned short *)from;
    char narrow[140];
    int index;
    for (index = 0; index < room && index < 139 && units[index] != 0; index++) {
        narrow[index] = (char)units[index];
    }
    narrow[index] = 0;
    put(name);
    put(" [");
    put(narrow);
    put("]\r\n");
}

static void count(const char *name, UINT32 flags, int with_paths, int with_modes) {
    UINT32 paths = 0x77, modes = 0x77;
    LONG answer;
    SetLastError(1234);
    answer = GetDisplayConfigBufferSizes(flags, with_paths ? &paths : NULL, with_modes ? &modes : NULL);
    put(name);
    put_value(" answer", (DWORD)answer);
    put_value(" paths", paths);
    put_value(" modes", modes);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void filled(const char *name, UINT32 flags, UINT32 paths, UINT32 modes, UINT32 *topology) {
    UINT32 index, first = 0, second = 0, np = paths, nm = modes;
    LONG answer;
    for (index = 0; index < sizeof path / 4; index++) {
        ((UINT32 *)path)[index] = 0x5a5a5a5au;
    }
    for (index = 0; index < sizeof mode / 4; index++) {
        ((UINT32 *)mode)[index] = 0x5a5a5a5au;
    }
    SetLastError(1234);
    answer = QueryDisplayConfig(flags, &np, path, &nm, mode, topology);
    for (index = 0; index < sizeof path / 4; index++) {
        first += ((UINT32 *)path)[index] != 0x5a5a5a5au;
    }
    for (index = 0; index < sizeof mode / 4; index++) {
        second += ((UINT32 *)mode)[index] != 0x5a5a5a5au;
    }
    put(name);
    put_value(" answer", (DWORD)answer);
    put_value(" paths", np);
    put_value(" modes", nm);
    put_value(" error", GetLastError());
    put_value(" path.words", first);
    put_value(" mode.words", second);
    put("\r\n");
}

static LONG asked(const char *name, UINT32 type, UINT32 size, UINT32 id, LUID adapter) {
    Header *header = (Header *)raw;
    LONG answer;
    paint();
    header->type = type;
    header->size = size;
    header->adapter = adapter;
    header->id = id;
    SetLastError(1234);
    answer = DisplayConfigGetDeviceInfo(header);
    put(name);
    put_value(" answer", (DWORD)answer);
    put_value(" error", GetLastError());
    put("\r\n");
    return answer;
}

static void others(void) {
    UINT32 one = 1;
    LUID adapter, other;
    query("probe.active", 2, 8, 16, NULL);
    adapter = path[0].source.adapter;
    other = adapter;
    other.low += 1;
    count("count.all.aware", 0x11, 1, 1);
    count("count.database", 4, 1, 1);
    count("count.database.aware", 0x14, 1, 1);
    count("count.aware", 0x10, 1, 1);
    count("count.no.paths", 2, 0, 1);
    count("count.no.modes", 2, 1, 0);
    count("count.high", 0x22, 1, 1);
    filled("fill.active", 2, 8, 16, NULL);
    words("mode.target", (const UINT32 *)&mode[0] + 4, 12);
    words("mode.source", (const UINT32 *)&mode[1] + 4, 12);
    steady("path.full");
    filled("fill.all", 1, 8, 16, NULL);
    filled("fill.all.aware", 0x11, 8, 16, NULL);
    filled("fill.database", 4, 8, 16, NULL);
    filled("fill.short.paths", 2, 0, 16, NULL);
    filled("fill.short.modes", 2, 8, 1, NULL);
    steady("path.short");
    filled("fill.no.modes", 2, 8, 0, NULL);
    steady("path.none");
    filled("fill.aware.exact", 0x12, 1, 2, NULL);
    steady("path.aware");
    asked("info.source", 1, 84, 0, adapter);
    words("info.source.tail", raw + 21, 1);
    asked("info.source.long", 1, 100, 0, adapter);
    asked("info.source.luid", 1, 84, 0, other);
    asked("info.source.small", 1, 20, 0, adapter);
    asked("info.target.short", 2, 419, path[0].target.id, adapter);
    asked("info.target.luid", 2, 420, path[0].target.id, other);
    asked("info.target", 2, 420, path[0].target.id, adapter);
    words("info.target.head", raw + 5, 4);
    text("info.target.name", raw + 9, 64);
    text("info.target.path", raw + 41, 128);
    words("info.target.end", raw + 104, 2);
    asked("info.preferred", 3, 80, path[0].target.id, adapter);
    words("info.preferred.words", raw + 5, 16);
    asked("info.adapter", 4, 276, 0x777, adapter);
    text("info.adapter.path", raw + 5, 128);
    words("info.adapter.tail", raw + 68, 1);
    asked("info.adapter.luid", 4, 276, 0, other);
    asked("info.base", 6, 24, path[0].target.id, adapter);
    words("info.base.words", raw + 5, 2);
    asked("info.color", 9, 32, path[0].target.id, adapter);
    words("info.color.words", raw + 5, 4);
    asked("info.white", 11, 24, path[0].target.id, adapter);
    words("info.white.words", raw + 5, 2);
    put_value("null.path answer", (DWORD)QueryDisplayConfig(2, &one, NULL, &one, mode, NULL));
    put("\r\n");
    one = 8;
    put_value("null.mode answer", (DWORD)QueryDisplayConfig(2, &one, path, &one, NULL, NULL));
    put("\r\n");
    put_value("info.null answer", (DWORD)DisplayConfigGetDeviceInfo(NULL));
    put("\r\n");
}

void entry(void) {
    UINT32 topology = 0x77, np = 1;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GetSystemMetrics(0);
    put("dispcfg: start\r\n");
    sizes("sizes.active", 2);
    sizes("sizes.all.none", 0);
    sizes("sizes.bad", 0x80000000u);
    sizes("sizes.two", 3);
    put_value("sizes.null answer", (DWORD)GetDisplayConfigBufferSizes(2, NULL, &np));
    put("\r\n");
    query("query.active", 2, 8, 16, NULL);
    shown();
    source_name();
    query("query.exact", 2, 1, 2, NULL);
    query("query.short.paths", 2, 0, 16, NULL);
    query("query.short.modes", 2, 8, 1, NULL);
    query("query.bad", 0x80000000u, 8, 16, NULL);
    query("query.active.topology", 2, 8, 16, &topology);
    topology = 0x77;
    query("query.database", 4, 8, 16, &topology);
    put_value("topology", topology);
    put("\r\n");
    query("query.database.null", 4, 8, 16, NULL);
    others();
    put("dispcfg: end\r\n");
    ExitProcess(42);
}
