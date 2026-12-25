/*
 * Direct3D 9 の立体のテクスチャの規則 (d3d9): 作れる引数の組、段の並び、箱の Lock、UpdateTexture、参照の数。
 */
#include "d3d9guard.h"

static DWORD what(void *made) {
    return made == NULL ? 0u : (made == (void *)0xCCCCCCCCu ? 2u : 1u);
}

static void key(const char *name, const DWORD *words, DWORD count) {
    DWORD i;
    put(name);
    for (i = 0; i < count; i++) {
        put(".");
        put_hex(words[i]);
    }
}

typedef struct {
    const char *name;
    DWORD words[4];
} NAMED;

static const NAMED IDS[] = {
    {"unknown", {0x00000000u, 0x00000000u, 0x000000C0u, 0x46000000u}},
    {"resource", {0x05EEC05Du, 0x43628F7Du, 0xBAD199B9u, 0x04C757F3u}},
    {"base", {0x580CA87Eu, 0x4D541D3Cu, 0xD3B71D99u, 0xCE98C2E3u}},
    {"texture", {0x85C31227u, 0x4F003DE5u, 0x1AF13A9Bu, 0xB5188CC3u}},
    {"cube", {0xFFF32F81u, 0x473AD953u, 0xD6932392u, 0x3FA9AB52u}},
    {"volume_texture", {0x2518526Cu, 0x4111E789u, 0xEF47B9A7u, 0xE6138D32u}},
    {"volume", {0x24F416E6u, 0x4AA71F67u, 0x3FD38EB8u, 0xA128316Fu}},
    {"surface", {0x0CFBAF3Au, 0x429A9FF6u, 0x79A2B399u, 0x9BB8F86Au}},
    {"device", {0xD0223B96u, 0x43FDBF7Au, 0x3BA4BD92u, 0xEBB9820Du}},
};

/* 方法 `slot` (QueryInterface か GetContainer) の、番号ごとの答え。 */
static void ask(const char *name, void *object, DWORD slot, void *expected) {
    DWORD words[2];
    void *seen;
    DWORD i, hr;
    for (i = 0; i < sizeof(IDS) / sizeof(IDS[0]); i++) {
        seen = (void *)0xCCCCCCCCu;
        hr = SLOT(CALL2, object, slot)(object, (DWORD)IDS[i].words, (DWORD)&seen);
        words[0] = what(seen);
        words[1] = seen == expected;
        put(name);
        put(".");
        d3d_words(IDS[i].name, hr, words, 2);
        if (hr == 0) {
            SLOT(CALL0, seen, 2)(seen);
        }
    }
}

/* 資源とテクスチャに共通の方法。どのテクスチャでも同じ番号。 */
static void common(void *made) {
    DWORD data = 0x12345678u, back = 0, size = 4;
    void *seen = NULL;
    ask(" query", made, 0, made);
    line(" device", SLOT(CALL1, made, TEXTURE9_GET_DEVICE)(made, (DWORD)&seen));
    line(" device.same", seen == dev);
    SLOT(CALL0, seen, 2)(seen);
    line(" private.set", SLOT(CALL4, made, TEXTURE9_SET_PRIVATE_DATA)(made, (DWORD)IDS[0].words, (DWORD)&data, 4, 0));
    line(" private.get", SLOT(CALL3, made, TEXTURE9_GET_PRIVATE_DATA)(made, (DWORD)IDS[0].words, (DWORD)&back, (DWORD)&size));
    line("  value", back);
    line(" private.free", SLOT(CALL1, made, TEXTURE9_FREE_PRIVATE_DATA)(made, (DWORD)IDS[0].words));
    line(" priority.set", SLOT(CALL1, made, TEXTURE9_SET_PRIORITY)(made, 5));
    line(" priority", SLOT(CALL0, made, TEXTURE9_GET_PRIORITY)(made));
    SLOT(CALL0, made, TEXTURE9_PRE_LOAD)(made);
    line(" lod.set", SLOT(CALL1, made, TEXTURE9_SET_LOD)(made, 1));
    line(" lod.beyond", SLOT(CALL1, made, TEXTURE9_SET_LOD)(made, 99));
    line(" lod", SLOT(CALL0, made, TEXTURE9_GET_LOD)(made));
    SLOT(CALL1, made, TEXTURE9_SET_LOD)(made, 0);
    line(" filter.set", SLOT(CALL1, made, TEXTURE9_SET_AUTO_GEN_FILTER_TYPE)(made, 1));
    line(" filter", SLOT(CALL0, made, TEXTURE9_GET_AUTO_GEN_FILTER_TYPE)(made));
    SLOT(CALL0, made, TEXTURE9_GENERATE_MIP_SUB_LEVELS)(made);
    line(" refs", count_of(made));
}

/* 装置に据えたテクスチャ。 */
static void bind(void *made) {
    void *seen = NULL;
    line(" bind", SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)made));
    line(" bind.refs", count_of(made));
    line(" bind.get", SLOT(CALL2, dev, DEVICE9_GET_TEXTURE)(dev, 0, (DWORD)&seen));
    line(" bind.same", seen == made);
    if (seen != NULL) {
        SLOT(CALL0, seen, 2)(seen);
    }
    line(" unbind", SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, 0));
}

/* 幅・高さ・奥行き・段・使い道・形式・置き場。 */
static const DWORD VOLUMES[][7] = {
    {16, 8, 4, 1, 0, 21, 1}, {16, 8, 4, 0, 0, 21, 1}, {16, 8, 32, 0, 0, 21, 2}, {16, 8, 4, 1, 0, 21, 0}, {16, 8, 4, 6, 0, 21, 1},
    {0, 8, 4, 1, 0, 21, 1}, {16, 8, 0, 1, 0, 21, 1}, {5, 3, 7, 0, 0, 22, 1}, {2048, 1, 1, 1, 0, 21, 3}, {2049, 1, 1, 1, 0, 21, 3},
    {16, 8, 4, 1, 1, 21, 0}, {16, 8, 4, 1, 0x200, 21, 0}, {16, 8, 4, 1, 0, 0x31545844u, 1}, {16, 8, 4, 1, 0, 0, 1}, {16, 8, 4, 1, 0, 80, 0},
    {2049, 1, 1, 1, 0, 21, 1}, {1, 1, 2049, 1, 0, 21, 2}, {5, 3, 4, 1, 0, 0x31545844u, 1}, {4, 4, 3, 0, 0, 0x31545844u, 1}, {16, 8, 4, 1, 0x400, 21, 1},
    {16, 8, 4, 1, 2, 80, 0}, {16, 8, 4, 0, 0, 23, 1}, {16, 8, 4, 1, 0, 21, 4}, {16, 8, 4, 1, 0x200, 21, 1}, {16, 8, 4, 1, 0x200, 21, 2},
};

static void volume(const DWORD *want) {
    static const DWORD PART[6] = {4, 2, 12, 6, 1, 3};
    static const DWORD BEYOND[6] = {4, 2, 17, 6, 1, 3};
    void *made = (void *)0xCCCCCCCCu;
    void *level_of = NULL;
    void *owner = NULL;
    DWORD words[8];
    DWORD locked[3];
    DWORD level, levels, hr;
    BYTE *base = NULL;
    hr = SLOT(CALL9, dev, DEVICE9_CREATE_VOLUME_TEXTURE)(dev, want[0], want[1], want[2], want[3], want[4], want[5], want[6], (DWORD)&made, 0);
    key("volume", want, 7);
    line("", hr);
    line(" out", what(made));
    if (hr != 0) {
        return;
    }
    levels = SLOT(CALL0, made, VOLUMETEXTURE9_GET_LEVEL_COUNT)(made);
    line(" type", SLOT(CALL0, made, VOLUMETEXTURE9_GET_TYPE)(made));
    line(" levels", levels);
    line(" dev.refs", count_of(dev));
    for (level = 0; level <= levels; level++) {
        d3d_fill(words, 8, 0xCCCCCCCCu);
        hr = SLOT(CALL2, made, VOLUMETEXTURE9_GET_LEVEL_DESC)(made, level, (DWORD)words);
        d3d_words(" desc", hr, words, 8);
        d3d_fill(locked, 3, 0xCCCCCCCCu);
        hr = SLOT(CALL4, made, VOLUMETEXTURE9_LOCK_BOX)(made, level, (DWORD)locked, 0, 0);
        d3d_words(" lock", hr, locked, 2);
        line(" unlock", SLOT(CALL1, made, VOLUMETEXTURE9_UNLOCK_BOX)(made, level));
    }
    if (want[0] == 16) {
        hr = SLOT(CALL4, made, VOLUMETEXTURE9_LOCK_BOX)(made, 0, (DWORD)locked, 0, 0);
        base = hr == 0 ? (BYTE *)locked[2] : NULL;
        SLOT(CALL1, made, VOLUMETEXTURE9_UNLOCK_BOX)(made, 0);
        hr = SLOT(CALL4, made, VOLUMETEXTURE9_LOCK_BOX)(made, 0, (DWORD)locked, (DWORD)PART, 0);
        locked[2] = hr == 0 ? (DWORD)((BYTE *)locked[2] - base) : 0;
        d3d_words(" lock.part", hr, locked, 3);
        line(" lock.twice", SLOT(CALL4, made, VOLUMETEXTURE9_LOCK_BOX)(made, 0, (DWORD)locked, 0, 0));
        line(" unlock", SLOT(CALL1, made, VOLUMETEXTURE9_UNLOCK_BOX)(made, 0));
        line(" lock.beyond", SLOT(CALL4, made, VOLUMETEXTURE9_LOCK_BOX)(made, 0, (DWORD)locked, (DWORD)BEYOND, 0));
        SLOT(CALL1, made, VOLUMETEXTURE9_UNLOCK_BOX)(made, 0);
        line(" dirty", SLOT(CALL1, made, VOLUMETEXTURE9_ADD_DIRTY_BOX)(made, (DWORD)PART));
        line(" dirty.beyond", SLOT(CALL1, made, VOLUMETEXTURE9_ADD_DIRTY_BOX)(made, (DWORD)BEYOND));
    }
    line(" level", SLOT(CALL2, made, VOLUMETEXTURE9_GET_VOLUME_LEVEL)(made, 0, (DWORD)&level_of));
    line("  refs", count_of(level_of));
    d3d_fill(words, 8, 0xCCCCCCCCu);
    hr = SLOT(CALL1, level_of, VOLUME9_GET_DESC)(level_of, (DWORD)words);
    d3d_words("  desc", hr, words, 8);
    line("  device", SLOT(CALL1, level_of, VOLUME9_GET_DEVICE)(level_of, (DWORD)&owner));
    line("  same", owner == dev);
    d3d_release("  device.release", owner);
    d3d_release("  release", level_of);
    d3d_release(" release", made);
}

static void *volume_of(DWORD levels, DWORD usage, DWORD format, DWORD pool) {
    void *made = NULL;
    line("volume.of", SLOT(CALL9, dev, DEVICE9_CREATE_VOLUME_TEXTURE)(dev, 16, 8, 4, levels, usage, format, pool, (DWORD)&made, 0));
    return made;
}

static void uses(void) {
    static const DWORD PARTS[][6] = {{4, 4, 12, 8, 1, 3}, {0, 0, 16, 8, 0, 4}, {4, 0, 8, 4, 2, 3}, {3, 0, 8, 4, 2, 3}, {4, 0, 8, 4, 2, 2}, {4, 0, 4, 4, 2, 3}, {4, 0, 8, 4, 3, 5}, {8, 0, 4, 4, 0, 1}};
    static const DWORD FORMATS[2] = {D3DFMT_A8R8G8B8, 0x31545844u};
    void *made = volume_of(2, 0, D3DFMT_A8R8G8B8, MANAGED);
    void *system = volume_of(2, 0, D3DFMT_A8R8G8B8, SYSTEMMEM);
    void *shown = volume_of(2, 0, D3DFMT_A8R8G8B8, DEFAULT);
    void *lively = volume_of(1, 0x200, D3DFMT_A8R8G8B8, DEFAULT);
    void *part = NULL;
    BYTE *base;
    DWORD locked[3];
    DWORD i, k, hr;
    if (made == NULL || system == NULL || shown == NULL) {
        return;
    }
    common(made);
    bind(made);
    SLOT(CALL2, made, VOLUMETEXTURE9_GET_VOLUME_LEVEL)(made, 1, (DWORD)&part);
    ask("part.query", part, 0, part);
    ask("part.container", part, VOLUME9_GET_CONTAINER, made);
    hr = SLOT(CALL3, part, VOLUME9_LOCK_BOX)(part, (DWORD)locked, 0, 0);
    d3d_words("part.lock", hr, locked, 2);
    line("part.lock.texture", SLOT(CALL4, made, VOLUMETEXTURE9_LOCK_BOX)(made, 1, (DWORD)locked, 0, 0));
    line("part.unlock", SLOT(CALL0, part, VOLUME9_UNLOCK_BOX)(part));
    line("part.unlock.twice", SLOT(CALL0, part, VOLUME9_UNLOCK_BOX)(part));
    d3d_release("part.release", part);
    try_line("level.null", made, VOLUMETEXTURE9_GET_VOLUME_LEVEL, 2, 0, 0, 0, 0);
    part = (void *)0xCCCCCCCCu;
    line("level.beyond", SLOT(CALL2, made, VOLUMETEXTURE9_GET_VOLUME_LEVEL)(made, 2, (DWORD)&part));
    line(" out", what(part));
    try_line("desc.null", made, VOLUMETEXTURE9_GET_LEVEL_DESC, 2, 0, 0, 0, 0);
    try_line("lock.null", made, VOLUMETEXTURE9_LOCK_BOX, 4, 0, 0, 0, 0);
    SLOT(CALL1, made, VOLUMETEXTURE9_UNLOCK_BOX)(made, 0);
    line("dirty.whole", SLOT(CALL1, made, VOLUMETEXTURE9_ADD_DIRTY_BOX)(made, 0));
    for (k = 0; k < 2; k++) {
        part = volume_of(1, 0, FORMATS[k], MANAGED);
        if (part == NULL) {
            continue;
        }
        SLOT(CALL4, part, VOLUMETEXTURE9_LOCK_BOX)(part, 0, (DWORD)locked, 0, 0);
        base = (BYTE *)locked[2];
        SLOT(CALL1, part, VOLUMETEXTURE9_UNLOCK_BOX)(part, 0);
        for (i = 0; i < sizeof(PARTS) / sizeof(PARTS[0]); i++) {
            d3d_fill(locked, 3, 0xCCCCCCCCu);
            hr = SLOT(CALL4, part, VOLUMETEXTURE9_LOCK_BOX)(part, 0, (DWORD)locked, (DWORD)PARTS[i], 0);
            locked[2] = hr == 0 ? (DWORD)((BYTE *)locked[2] - base) : locked[2];
            d3d_words("box", hr, locked, 3);
            line(" unlock", SLOT(CALL1, part, VOLUMETEXTURE9_UNLOCK_BOX)(part, 0));
            line(" dirty", SLOT(CALL1, part, VOLUMETEXTURE9_ADD_DIRTY_BOX)(part, (DWORD)PARTS[i]));
        }
        d3d_release("box.release", part);
    }
    if (lively != NULL) {
        for (i = 0; i < 2; i++) {
            hr = SLOT(CALL4, lively, VOLUMETEXTURE9_LOCK_BOX)(lively, 0, (DWORD)locked, 0, i == 0 ? 0u : 0x2000u);
            d3d_words("lively.lock", hr, locked, 2);
            line("lively.unlock", SLOT(CALL1, lively, VOLUMETEXTURE9_UNLOCK_BOX)(lively, 0));
        }
        d3d_release("lively.release", lively);
    }
    line("update", SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)system, (DWORD)shown));
    line("update.managed", SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)made, (DWORD)shown));
    line("update.back", SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)shown, (DWORD)system));
    d3d_release("made.release", made);
    d3d_release("system.release", system);
    d3d_release("shown.release", shown);
}

/* 立体の段の画素を、箱の無い Lock で読み書きする。書くときは位置と種 `seed` の語、読むときは行ごとの和の代わりに語の並びを一つずつ出す。 */
static void paint(void *made, DWORD level, DWORD width, DWORD height, DWORD depth, DWORD seed, DWORD flags) {
    DWORD locked[3];
    DWORD x, y, z;
    if (SLOT(CALL4, made, VOLUMETEXTURE9_LOCK_BOX)(made, level, (DWORD)locked, 0, flags) != 0) {
        line("paint.failed", level);
        return;
    }
    for (z = 0; z < depth; z++) {
        for (y = 0; y < height; y++) {
            DWORD *row = (DWORD *)((BYTE *)locked[2] + z * locked[1] + y * locked[0]);
            for (x = 0; x < width; x++) {
                row[x] = seed << 24 | z << 16 | y << 8 | x;
            }
        }
    }
    SLOT(CALL1, made, VOLUMETEXTURE9_UNLOCK_BOX)(made, level);
}

/* 段の中の、行ごとに `#` (元の画素) か `.` (他) を並べた地図。 */
static void show(const char *name, void *made, DWORD level, DWORD width, DWORD height, DWORD depth, DWORD seed) {
    DWORD locked[3];
    DWORD x, y, z;
    char text[64];
    put(name);
    if (SLOT(CALL4, made, VOLUMETEXTURE9_LOCK_BOX)(made, level, (DWORD)locked, 0, 0x10) != 0) {
        put("=refused\r\n");
        return;
    }
    put("=");
    for (z = 0; z < depth; z++) {
        for (y = 0; y < height; y++) {
            DWORD *row = (DWORD *)((BYTE *)locked[2] + z * locked[1] + y * locked[0]);
            for (x = 0; x < width; x++) {
                text[x] = row[x] == (seed << 24 | z << 16 | y << 8 | x) ? '#' : '.';
            }
            text[width] = 0;
            put(text);
            put("/");
        }
        put("|");
    }
    put("\r\n");
    SLOT(CALL1, made, VOLUMETEXTURE9_UNLOCK_BOX)(made, level);
}

static void *volume_sized(DWORD levels, DWORD usage, DWORD pool) {
    void *made = NULL;
    SLOT(CALL9, dev, DEVICE9_CREATE_VOLUME_TEXTURE)(dev, 8, 4, 4, levels, usage, D3DFMT_A8R8G8B8, pool, (DWORD)&made, 0);
    return made;
}

static void redraw(void *target) {
    paint(target, 0, 8, 4, 4, 0x77, 0);
    paint(target, 1, 4, 2, 2, 0x77, 0);
}

static void copied(const char *name, void *source, void *target) {
    line(name, SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)source, (DWORD)target));
    show(" top", target, 0, 8, 4, 4, 0x11);
    show(" next", target, 1, 4, 2, 2, 0x22);
}

/* UpdateTexture が写す所。写し先は動的な DEFAULT で、写した画素は `#`。 */
static void contents(void) {
    static const DWORD SMALL[6] = {1, 1, 3, 2, 1, 2};
    static const DWORD FAR_BOX[6] = {6, 2, 8, 4, 3, 4};
    static const DWORD FLAGS[3] = {0, 0x10, 0x8000};
    void *source = volume_sized(2, 0, SYSTEMMEM);
    void *target = volume_sized(2, 0x200, DEFAULT);
    void *part = NULL;
    DWORD locked[3];
    DWORD i;
    if (source == NULL || target == NULL) {
        line("contents.none", 1);
        return;
    }
    paint(source, 0, 8, 4, 4, 0x11, 0);
    paint(source, 1, 4, 2, 2, 0x22, 0);
    redraw(target);
    copied("copy.fresh", source, target);
    redraw(target);
    copied("copy.clean", source, target);
    SLOT(CALL1, source, VOLUMETEXTURE9_ADD_DIRTY_BOX)(source, (DWORD)SMALL);
    copied("copy.small", source, target);
    redraw(target);
    SLOT(CALL1, source, VOLUMETEXTURE9_ADD_DIRTY_BOX)(source, (DWORD)SMALL);
    SLOT(CALL1, source, VOLUMETEXTURE9_ADD_DIRTY_BOX)(source, (DWORD)FAR_BOX);
    copied("copy.two", source, target);
    for (i = 0; i < 3; i++) {
        redraw(target);
        SLOT(CALL4, source, VOLUMETEXTURE9_LOCK_BOX)(source, 0, (DWORD)locked, (DWORD)SMALL, FLAGS[i]);
        SLOT(CALL1, source, VOLUMETEXTURE9_UNLOCK_BOX)(source, 0);
        key("copy.lock", &FLAGS[i], 1);
        copied("", source, target);
    }
    redraw(target);
    for (i = 0; i < 7; i++) {
        DWORD one[6] = {0, 0, 1, 1, 0, 1};
        one[0] = i;
        one[2] = i + 1;
        SLOT(CALL1, source, VOLUMETEXTURE9_ADD_DIRTY_BOX)(source, (DWORD)one);
    }
    copied("copy.seven", source, target);
    redraw(target);
    SLOT(CALL4, source, VOLUMETEXTURE9_LOCK_BOX)(source, 1, (DWORD)locked, 0, 0);
    SLOT(CALL1, source, VOLUMETEXTURE9_UNLOCK_BOX)(source, 1);
    copied("copy.lock.next", source, target);
    redraw(target);
    SLOT(CALL2, source, VOLUMETEXTURE9_GET_VOLUME_LEVEL)(source, 0, (DWORD)&part);
    SLOT(CALL3, part, VOLUME9_LOCK_BOX)(part, (DWORD)locked, (DWORD)FAR_BOX, 0);
    SLOT(CALL0, part, VOLUME9_UNLOCK_BOX)(part);
    d3d_release("part.release", part);
    copied("copy.lock.volume", source, target);
    d3d_release("source.release", source);
    d3d_release("target.release", target);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9volume: start\r\n");
    open_device(64, 48);
    for (i = 0; i < sizeof(VOLUMES) / sizeof(VOLUMES[0]); i++) {
        volume(VOLUMES[i]);
    }
    uses();
    contents();
    close_device();
    put("d3d9volume: end\r\n");
    ExitProcess(42);
}
