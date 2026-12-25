/*
 * Direct3D 9 の立方体のテクスチャの規則 (d3d9): 作れる引数の組、面の並び、Lock、UpdateTexture、描く先、参照の数。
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

/* 縁・段・使い道・形式・置き場。 */
static const DWORD CUBES[][5] = {
    {64, 1, 0, 21, 1}, {64, 0, 0, 21, 1}, {64, 3, 0, 22, 2}, {64, 7, 0, 21, 0}, {64, 8, 0, 21, 1}, {0, 1, 0, 21, 1},
    {48, 0, 0, 21, 1}, {1, 0, 0, 21, 1}, {16384, 1, 0, 21, 3}, {16385, 1, 0, 21, 3}, {64, 1, 1, 21, 0}, {64, 1, 1, 21, 1},
    {64, 1, 0, 0, 1}, {64, 0, 0x400, 21, 1}, {64, 1, 2, 80, 0}, {64, 1, 0, 21, 4},
};

static void cube(const DWORD *want) {
    void *made = (void *)0xCCCCCCCCu;
    void *face = NULL;
    void *same = NULL;
    DWORD words[8];
    DWORD locked[2];
    DWORD i, level, levels, hr;
    BYTE *first;
    hr = SLOT(CALL7, dev, DEVICE9_CREATE_CUBE_TEXTURE)(dev, want[0], want[1], want[2], want[3], want[4], (DWORD)&made, 0);
    key("cube", want, 5);
    line("", hr);
    line(" out", what(made));
    if (hr != 0) {
        return;
    }
    levels = SLOT(CALL0, made, CUBETEXTURE9_GET_LEVEL_COUNT)(made);
    line(" type", SLOT(CALL0, made, CUBETEXTURE9_GET_TYPE)(made));
    line(" levels", levels);
    line(" dev.refs", count_of(dev));
    for (level = 0; level <= levels; level++) {
        d3d_fill(words, 8, 0xCCCCCCCCu);
        hr = SLOT(CALL2, made, CUBETEXTURE9_GET_LEVEL_DESC)(made, level, (DWORD)words);
        d3d_words(" desc", hr, words, 8);
    }
    for (i = 0; i < 7; i++) {
        face = (void *)0xCCCCCCCCu;
        hr = SLOT(CALL3, made, CUBETEXTURE9_GET_CUBE_MAP_SURFACE)(made, i, 0, (DWORD)&face);
        line(" face", hr);
        if (hr == 0) {
            line("  refs", count_of(face));
            line("  made.refs", count_of(made));
            SLOT(CALL3, made, CUBETEXTURE9_GET_CUBE_MAP_SURFACE)(made, i, 0, (DWORD)&same);
            line("  same", same == face);
            SLOT(CALL0, same, SURFACE9_RELEASE)(same);
            line("  type", SLOT(CALL0, face, SURFACE9_GET_TYPE)(face));
            d3d_release("  release", face);
        }
    }
    face = (void *)0xCCCCCCCCu;
    line(" face.level", SLOT(CALL3, made, CUBETEXTURE9_GET_CUBE_MAP_SURFACE)(made, 0, levels, (DWORD)&face));
    line(" face.out", what(face));
    if (want[0] <= 64) {
        first = NULL;
        for (i = 0; i < 7; i++) {
            d3d_fill(locked, 2, 0xCCCCCCCCu);
            hr = SLOT(CALL5, made, CUBETEXTURE9_LOCK_RECT)(made, i, 0, (DWORD)locked, 0, 0);
            words[0] = locked[0];
            words[1] = 0;
            if (hr == 0) {
                first = i == 0 ? (BYTE *)locked[1] : first;
                words[1] = (DWORD)((BYTE *)locked[1] - first);
            }
            d3d_words(" lock", hr, words, 2);
            line(" unlock", SLOT(CALL2, made, CUBETEXTURE9_UNLOCK_RECT)(made, i, 0));
        }
    }
    d3d_release(" release", made);
}

static void *cube_of(DWORD edge, DWORD levels, DWORD usage, DWORD format, DWORD pool) {
    void *made = NULL;
    line("cube.of", SLOT(CALL7, dev, DEVICE9_CREATE_CUBE_TEXTURE)(dev, edge, levels, usage, format, pool, (DWORD)&made, 0));
    return made;
}

/* 面 `face` の段 `level` を値 `seed` から始まる値で埋める。 */
static void fill(void *made, DWORD face, DWORD level, DWORD edge, DWORD seed) {
    DWORD locked[2];
    DWORD x, y, hr;
    hr = SLOT(CALL5, made, CUBETEXTURE9_LOCK_RECT)(made, face, level, (DWORD)locked, 0, 0);
    if (hr != 0) {
        line("fill.failed", hr);
        return;
    }
    for (y = 0; y < edge; y++) {
        for (x = 0; x < edge; x++) {
            *(DWORD *)(locked[1] + y * locked[0] + 4 * x) = seed + (y << 8) + x;
        }
    }
    SLOT(CALL2, made, CUBETEXTURE9_UNLOCK_RECT)(made, face, level);
}

/* DEFAULT の面を写して、隅の二つの画素を読む。 */
static void look(const char *name, void *made, DWORD face, DWORD level, DWORD edge) {
    void *from = NULL;
    void *into = NULL;
    DWORD locked[2];
    DWORD words[3] = {0, 0, 0};
    DWORD hr;
    SLOT(CALL3, made, CUBETEXTURE9_GET_CUBE_MAP_SURFACE)(made, face, level, (DWORD)&from);
    SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, edge, edge, D3DFMT_A8R8G8B8, SYSTEMMEM, (DWORD)&into, 0);
    hr = SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET_DATA)(dev, (DWORD)from, (DWORD)into);
    if (SLOT(CALL3, into, SURFACE9_LOCK_RECT)(into, (DWORD)locked, 0, 0x10) == 0) {
        words[0] = *(DWORD *)locked[1];
        words[1] = *(DWORD *)(locked[1] + (edge - 1) * locked[0] + 4 * (edge - 1));
        SLOT(CALL0, into, SURFACE9_UNLOCK_RECT)(into);
    }
    d3d_words(name, hr, words, 2);
    SLOT(CALL0, into, SURFACE9_RELEASE)(into);
    SLOT(CALL0, from, SURFACE9_RELEASE)(from);
}

static void uses(void) {
    static const DWORD NONE[5] = {0, 0, 0, 0, 0};
    static const DWORD PART[4] = {1, 2, 5, 7};
    static const DWORD BEYOND[4] = {1, 2, 17, 7};
    static const DWORD CORNER_ONLY[4] = {15, 14, 99, 98};
    void *made = cube_of(16, 0, 0, D3DFMT_A8R8G8B8, SYSTEMMEM);
    void *shown = cube_of(16, 0, 1, D3DFMT_A8R8G8B8, DEFAULT);
    void *other = cube_of(8, 0, 1, D3DFMT_A8R8G8B8, DEFAULT);
    void *managed = cube_of(16, 2, 0, D3DFMT_A8R8G8B8, MANAGED);
    void *flat = texture_of(16, 16, 1, D3DFMT_A8R8G8B8, DEFAULT);
    void *lively = cube_of(16, 1, 0x200, D3DFMT_A8R8G8B8, DEFAULT);
    void *face = NULL;
    void *plain;
    BYTE *base;
    DWORD locked[2];
    DWORD words[2];
    DWORD i, hr;
    if (made == NULL || shown == NULL || managed == NULL || other == NULL) {
        return;
    }
    common(managed);
    bind(managed);
    SLOT(CALL3, managed, CUBETEXTURE9_GET_CUBE_MAP_SURFACE)(managed, 2, 1, (DWORD)&face);
    ask("face.query", face, 0, face);
    ask("face.container", face, SURFACE9_GET_CONTAINER, managed);
    d3d_release("face.release", face);
    try_line("face.null", managed, CUBETEXTURE9_GET_CUBE_MAP_SURFACE, 3, 0, 0, 0, 0);
    try_line("desc.null", managed, CUBETEXTURE9_GET_LEVEL_DESC, 2, 0, 0, 0, 0);
    try_call("lock.null", managed, CUBETEXTURE9_LOCK_RECT, 5, NONE);
    SLOT(CALL2, managed, CUBETEXTURE9_UNLOCK_RECT)(managed, 0, 0);
    SLOT(CALL5, managed, CUBETEXTURE9_LOCK_RECT)(managed, 1, 0, (DWORD)locked, 0, 0);
    base = (BYTE *)locked[1];
    line("lock.twice", SLOT(CALL5, managed, CUBETEXTURE9_LOCK_RECT)(managed, 1, 0, (DWORD)locked, 0, 0));
    line("lock.other", SLOT(CALL5, managed, CUBETEXTURE9_LOCK_RECT)(managed, 2, 0, (DWORD)locked, 0, 0));
    line("unlock.other", SLOT(CALL2, managed, CUBETEXTURE9_UNLOCK_RECT)(managed, 2, 0));
    line("unlock", SLOT(CALL2, managed, CUBETEXTURE9_UNLOCK_RECT)(managed, 1, 0));
    line("unlock.twice", SLOT(CALL2, managed, CUBETEXTURE9_UNLOCK_RECT)(managed, 1, 0));
    hr = SLOT(CALL5, managed, CUBETEXTURE9_LOCK_RECT)(managed, 1, 0, (DWORD)locked, (DWORD)PART, 0);
    words[0] = locked[0];
    words[1] = (DWORD)((BYTE *)locked[1] - base);
    d3d_words("lock.part", hr, words, 2);
    SLOT(CALL2, managed, CUBETEXTURE9_UNLOCK_RECT)(managed, 1, 0);
    line("lock.beyond", SLOT(CALL5, managed, CUBETEXTURE9_LOCK_RECT)(managed, 1, 0, (DWORD)locked, (DWORD)BEYOND, 0));
    SLOT(CALL2, managed, CUBETEXTURE9_UNLOCK_RECT)(managed, 1, 0);
    line("lock.corner", SLOT(CALL5, managed, CUBETEXTURE9_LOCK_RECT)(managed, 1, 0, (DWORD)locked, (DWORD)CORNER_ONLY, 0));
    SLOT(CALL2, managed, CUBETEXTURE9_UNLOCK_RECT)(managed, 1, 0);
    line("lock.level", SLOT(CALL5, managed, CUBETEXTURE9_LOCK_RECT)(managed, 1, 2, (DWORD)locked, 0, 0));
    line("dirty", SLOT(CALL2, managed, CUBETEXTURE9_ADD_DIRTY_RECT)(managed, 1, (DWORD)PART));
    line("dirty.whole", SLOT(CALL2, managed, CUBETEXTURE9_ADD_DIRTY_RECT)(managed, 1, 0));
    line("dirty.beyond", SLOT(CALL2, managed, CUBETEXTURE9_ADD_DIRTY_RECT)(managed, 1, (DWORD)BEYOND));
    line("dirty.face", SLOT(CALL2, managed, CUBETEXTURE9_ADD_DIRTY_RECT)(managed, 6, 0));
    plain = texture_of(16, 16, 0, D3DFMT_A8R8G8B8, SYSTEMMEM);
    line("plain.beyond", SLOT(CALL4, plain, TEXTURE9_LOCK_RECT)(plain, 0, (DWORD)locked, (DWORD)BEYOND, 0));
    SLOT(CALL1, plain, TEXTURE9_UNLOCK_RECT)(plain, 0);
    try_line("plain.lock.null", plain, TEXTURE9_LOCK_RECT, 4, 0, 0, 0, 0);
    try_line("plain.desc.null", plain, TEXTURE9_GET_LEVEL_DESC, 2, 0, 0, 0, 0);
    try_line("plain.level.null", plain, TEXTURE9_GET_SURFACE_LEVEL, 2, 0, 0, 0, 0);
    d3d_release("plain.release", plain);
    try_call("shown.lock.null", shown, CUBETEXTURE9_LOCK_RECT, 5, NONE);
    if (lively != NULL) {
        for (i = 0; i < 2; i++) {
            line("lively.lock", SLOT(CALL5, lively, CUBETEXTURE9_LOCK_RECT)(lively, 0, 0, (DWORD)locked, 0, i == 0 ? 0u : 0x2000u));
            line("lively.pitch", locked[0]);
            line("lively.unlock", SLOT(CALL2, lively, CUBETEXTURE9_UNLOCK_RECT)(lively, 0, 0));
        }
        d3d_release("lively.release", lively);
    }
    for (i = 0; i < 6; i++) {
        fill(made, i, 0, 16, 0x10000000u * (i + 1));
        fill(made, i, 1, 8, 0x10000000u * (i + 1) + 0x10000u);
    }
    line("update", SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)made, (DWORD)shown));
    look("update.0", shown, 0, 0, 16);
    look("update.5", shown, 5, 0, 16);
    look("update.5.1", shown, 5, 1, 8);
    fill(made, 3, 0, 16, 0x77000000u);
    fill(made, 4, 1, 8, 0x66000000u);
    line("update.one", SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)made, (DWORD)shown));
    look("update.3", shown, 3, 0, 16);
    look("update.4.1", shown, 4, 1, 8);
    line("update.smaller", SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)made, (DWORD)other));
    look("update.smaller.3", other, 3, 0, 8);
    line("update.flat", SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)made, (DWORD)flat));
    line("update.managed", SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)managed, (DWORD)shown));
    line("target", (SLOT(CALL3, shown, CUBETEXTURE9_GET_CUBE_MAP_SURFACE)(shown, 1, 0, (DWORD)&face), SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)face)));
    clear_target(0xFF123456u);
    look("target.pixel", shown, 1, 0, 16);
    look("target.other", shown, 2, 0, 16);
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)target);
    d3d_release("target.release", face);
    d3d_release("made.release", made);
    d3d_release("shown.release", shown);
    d3d_release("other.release", other);
    d3d_release("managed.release", managed);
    d3d_release("flat.release", flat);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9cube: start\r\n");
    open_device(64, 48);
    for (i = 0; i < sizeof(CUBES) / sizeof(CUBES[0]); i++) {
        cube(CUBES[i]);
    }
    uses();
    close_device();
    put("d3d9cube: end\r\n");
    ExitProcess(42);
}
