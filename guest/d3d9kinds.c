/*
 * Direct3D 9 のクエリ・立方体と立体のテクスチャ・装置の Reset の規則 (d3d9)。作れる引数の組、答える大きさ、段の面の並び、参照の数。
 */
#include "d3d9target.h"

IMPORT void WINAPI Sleep(DWORD ms);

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

static void query(DWORD kind) {
    void *made = (void *)0xCCCCCCCCu;
    void *owner = NULL;
    static DWORD words[256];
    DWORD hr = SLOT(CALL2, dev, DEVICE9_CREATE_QUERY)(dev, kind, (DWORD)&made);
    DWORD size, i;
    key("query", &kind, 1);
    line("", hr);
    line(" out", what(made));
    line(" probe", SLOT(CALL2, dev, DEVICE9_CREATE_QUERY)(dev, kind, 0));
    if (hr != 0) {
        return;
    }
    size = SLOT(CALL0, made, QUERY9_GET_DATA_SIZE)(made);
    line(" type", SLOT(CALL0, made, QUERY9_GET_TYPE)(made));
    line(" size", size);
    line(" dev.refs", count_of(dev));
    line(" device", SLOT(CALL1, made, QUERY9_GET_DEVICE)(made, (DWORD)&owner));
    line(" same", owner == dev);
    d3d_release(" device.release", owner);
    d3d_fill(words, 256, 0xCCCCCCCCu);
    line(" data.fresh", SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)words, size, 0));
    line(" issue.none", SLOT(CALL1, made, QUERY9_ISSUE)(made, 0));
    line(" issue.both", SLOT(CALL1, made, QUERY9_ISSUE)(made, 3));
    line(" issue.begin", SLOT(CALL1, made, QUERY9_ISSUE)(made, 2));
    line(" issue.begin.again", SLOT(CALL1, made, QUERY9_ISSUE)(made, 2));
    line(" data.open", SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)words, size, 0));
    line(" issue.end", SLOT(CALL1, made, QUERY9_ISSUE)(made, 1));
    line(" issue.end.again", SLOT(CALL1, made, QUERY9_ISSUE)(made, 1));
    for (i = 0; i < 100000 && (hr = SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)words, size, 1)) == 1; i++) {
        Sleep(1);
    }
    line(" data", hr);
    line(" data.null", SLOT(CALL3, made, QUERY9_GET_DATA)(made, 0, 0, 1));
    line(" data.null.size", SLOT(CALL3, made, QUERY9_GET_DATA)(made, 0, size, 1));
    d3d_fill(words, 256, 0xCCCCCCCCu);
    line(" data.short", SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)words, size - 1, 1));
    line(" data.long", SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)words, size + 4, 1));
    line(" data.flag", SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)words, size, 2));
    line(" untouched", words[(size + 3) / 4] == 0xCCCCCCCCu);
    d3d_release(" release", made);
}

/* 隠れた面を数えるクエリの値。(0, 0) から 4 × 3 と、面の外。 */
static void occlusion(void) {
    static const float INSIDE[4] = {0, 0, 4, 3};
    static const float OUTSIDE[4] = {200, 200, 220, 220};
    static const float TEX[4] = {0, 0, 1, 1};
    void *made = NULL;
    DWORD count, i, k;
    if (SLOT(CALL2, dev, DEVICE9_CREATE_QUERY)(dev, 9, (DWORD)&made) != 0) {
        return;
    }
    for (k = 0; k < 4; k++) {
        SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
        SLOT(CALL1, made, QUERY9_ISSUE)(made, 2);
        if (k != 0) {
            draw_quad(k == 1 ? OUTSIDE : INSIDE, TEX, 0xFFFFFFFFu);
        }
        if (k == 3) {
            draw_quad(INSIDE, TEX, 0xFFFFFFFFu);
        }
        SLOT(CALL1, made, QUERY9_ISSUE)(made, 1);
        SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
        count = 0xCCCCCCCCu;
        for (i = 0; i < 100000 && SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)&count, 4, 1) == 1; i++) {
            Sleep(1);
        }
        line("occlusion", count);
    }
    d3d_release("occlusion.release", made);
}

/* 縁・段・使い道・形式・置き場。 */
static const DWORD CUBES[][5] = {
    {64, 1, 0, 21, 1}, {64, 0, 0, 21, 1}, {64, 3, 0, 22, 2}, {64, 7, 0, 21, 0}, {64, 8, 0, 21, 1}, {0, 1, 0, 21, 1},
    {48, 0, 0, 21, 1}, {1, 0, 0, 21, 1}, {16384, 1, 0, 21, 3}, {16385, 1, 0, 21, 3}, {64, 1, 1, 21, 0}, {64, 1, 1, 21, 1},
    {64, 1, 0, 0, 1}, {64, 1, 0, 0x31545844u, 1}, {6, 1, 0, 0x31545844u, 1}, {64, 0, 0x400, 21, 1}, {64, 1, 2, 80, 0}, {64, 1, 0, 21, 4},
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

/* 幅・高さ・奥行き・段・使い道・形式・置き場。 */
static const DWORD VOLUMES[][7] = {
    {16, 8, 4, 1, 0, 21, 1}, {16, 8, 4, 0, 0, 21, 1}, {16, 8, 32, 0, 0, 21, 2}, {16, 8, 4, 1, 0, 21, 0}, {16, 8, 4, 6, 0, 21, 1},
    {0, 8, 4, 1, 0, 21, 1}, {16, 8, 0, 1, 0, 21, 1}, {5, 3, 7, 0, 0, 22, 1}, {2048, 1, 1, 1, 0, 21, 3}, {2049, 1, 1, 1, 0, 21, 3},
    {16, 8, 4, 1, 1, 21, 0}, {16, 8, 4, 1, 0x200, 21, 0}, {16, 8, 4, 1, 0, 0x31545844u, 1}, {16, 8, 4, 1, 0, 0, 1}, {16, 8, 4, 1, 0, 80, 0},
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

static void parameters(DWORD *words) {
    d3d_fill(words, 14, 0);
    words[3] = 1;
    words[6] = 3;
    words[7] = (DWORD)window;
    words[8] = 1;
    words[10] = 80;
}

static void reset(const char *name, DWORD *words) {
    void *back = NULL;
    DWORD desc[8];
    DWORD hr;
    SetLastError(1234);
    hr = SLOT(CALL1, dev, DEVICE9_RESET)(dev, (DWORD)words);
    put("reset.");
    line(name, hr);
    line(" error", GetLastError());
    words[7] = words[7] == (DWORD)window;
    d3d_words(" words", 0, words, 14);
    line(" level", SLOT(CALL0, dev, DEVICE9_TEST_COOPERATIVE_LEVEL)(dev));
    line(" dev.refs", count_of(dev));
    if (hr == 0 && SLOT(CALL4, dev, DEVICE9_GET_BACK_BUFFER)(dev, 0, 0, 0, (DWORD)&back) == 0) {
        hr = SLOT(CALL1, back, SURFACE9_GET_DESC)(back, (DWORD)desc);
        d3d_words(" back", hr, desc, 8);
        d3d_release(" back.release", back);
    }
}

static void resets(void) {
    void *held = NULL;
    DWORD words[14];
    DWORD value = 0;
    parameters(words);
    reset("held", words); /* target を持ったまま */
    d3d_release("target.release", target);
    parameters(words);
    reset("free", words);
    render_state(137, 0);
    SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, CORNER_FVF);
    parameters(words);
    words[0] = 100;
    words[1] = 50;
    reset("size", words);
    line("state", SLOT(CALL2, dev, DEVICE9_GET_RENDER_STATE)(dev, 137, (DWORD)&value));
    line(" value", value);
    line("fvf", SLOT(CALL1, dev, DEVICE9_GET_FVF)(dev, (DWORD)&value));
    line(" value", value);
    parameters(words);
    words[9] = 1;
    reset("depth", words);
    parameters(words);
    words[6] = 1;
    words[3] = 2;
    reset("two", words);
    held = texture_of(16, 16, 0, D3DFMT_A8R8G8B8, MANAGED);
    parameters(words);
    reset("managed", words);
    d3d_release("managed.release", held);
    held = texture_of(16, 16, 0, D3DFMT_A8R8G8B8, DEFAULT);
    parameters(words);
    reset("default", words);
    line("create.lost", SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, 16, 16, 1, 0, D3DFMT_A8R8G8B8, MANAGED, (DWORD)&value, 0));
    line("scene.lost", SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev));
    line("present.lost", SLOT(CALL4, dev, DEVICE9_PRESENT)(dev, 0, 0, 0, 0));
    d3d_release("default.release", held);
    parameters(words);
    reset("again", words);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    parameters(words);
    reset("scene", words);
    line("scene.end", SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev));
    parameters(words);
    words[2] = 0x7FFFFFFFu;
    reset("format", words);
    parameters(words);
    reset("last", words);
    line("null", SLOT(CALL1, dev, DEVICE9_RESET)(dev, 0));
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9kinds: start\r\n");
    open_device(64, 48);
    for (i = 0; i < 21; i++) {
        query(i);
    }
    occlusion();
    for (i = 0; i < sizeof(CUBES) / sizeof(CUBES[0]); i++) {
        cube(CUBES[i]);
    }
    for (i = 0; i < sizeof(VOLUMES) / sizeof(VOLUMES[0]); i++) {
        volume(VOLUMES[i]);
    }
    if (corners != NULL) {
        SLOT(CALL4, dev, DEVICE9_SET_STREAM_SOURCE)(dev, 0, 0, 0, 0);
        d3d_release("corners.release", corners);
        corners = NULL;
    }
    resets();
    d3d_release("memory.release", memory);
    d3d_release("dev.release", dev);
    d3d_release("d3d.release", d3d);
    put("d3d9kinds: end\r\n");
    ExitProcess(42);
}
