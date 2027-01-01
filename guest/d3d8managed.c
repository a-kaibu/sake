/*
 * MANAGED のテクスチャの書き換えた段が、いつ描画に出るかを測る Direct3D 8 のゲスト。
 * 組ごとに二段の 8x8 のテクスチャを作り直し、二段目を描いた四つの区画の画素を書く。
 */
#include "d3d8dev.h"

#define RED 0xFFFF0000u
#define GREEN 0xFF00FF00u
#define BLUE 0xFF0000FFu
/* D3DFVF_XYZRHW | D3DFVF_TEX1 と、その一頂点の語の数。 */
#define FORM 0x104u
#define WORDS 6u
#define DEFAULT_POOL 0u
#define MANAGED_POOL 1u
#define SYSTEM_POOL 2u

static void *texture(DWORD levels, DWORD pool) {
    void *made = NULL;
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, levels, 0, D3DFMT_A8R8G8B8, pool, (DWORD)&made);
    return made;
}

/* テクスチャの段 `level` の矩形 `rect` (0 なら全て、辺は `side`) を色 `color` で塗る。 */
static void paint(void *tex, DWORD level, const DWORD *rect, DWORD side, DWORD color) {
    DWORD locked[2] = {0, 0};
    DWORD width = rect ? rect[2] - rect[0] : side;
    DWORD height = rect ? rect[3] - rect[1] : side;
    DWORD x, y;
    if (SLOT(CALL4, tex, TEXTURE8_LOCK_RECT)(tex, level, (DWORD)locked, (DWORD)rect, 0) != 0) {
        line("unlocked", level);
        return;
    }
    for (y = 0; y < height; y++) {
        DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
        for (x = 0; x < width; x++) {
            row[x] = color;
        }
    }
    SLOT(CALL1, tex, TEXTURE8_UNLOCK_RECT)(tex, level);
}

/* `tex` を一辺 `extent` の四角に描き、四つの区画の画素を書く。 */
static void show(const char *name, void *tex, float extent) {
    DWORD list[4 * WORDS];
    DWORD locked[2] = {0, 0};
    DWORD seen[4];
    DWORD i;
    DWORD hr;
    for (i = 0; i < 4; i++) {
        DWORD *into = list + i * WORDS;
        float right = i & 1 ? 1.0f : 0.0f;
        float low = i & 2 ? 1.0f : 0.0f;
        into[0] = bits(right * extent - 0.5f);
        into[1] = bits(low * extent - 0.5f);
        into[2] = bits(0.5f);
        into[3] = ONE;
        into[4] = bits(right);
        into[5] = bits(low);
    }
    hr = clear(1, 0, ONE, 0);
    hr |= call2(DEVICE8_SET_TEXTURE, 0, (DWORD)tex);
    call0(DEVICE8_BEGIN_SCENE);
    hr |= draw_up(5, 2, list, WORDS);
    call0(DEVICE8_END_SCENE);
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10);
    for (i = 0; i < 4; i++) {
        DWORD x = (DWORD)(extent * (i & 1 ? 0.75f : 0.25f));
        DWORD y = (DWORD)(extent * (i & 2 ? 0.75f : 0.25f));
        seen[i] = ((const DWORD *)(locked[1] + y * locked[0]))[x];
    }
    SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
    d3d_words(name, hr, seen, 4);
}

/* 二段とも赤で作り、二段目を一度描いた MANAGED のテクスチャ。 */
static void *drawn(void) {
    void *tex = texture(2, MANAGED_POOL);
    paint(tex, 0, NULL, 8, RED);
    paint(tex, 1, NULL, 4, RED);
    show(" first", tex, 4.0f);
    return tex;
}

static void lock_with(void *tex, DWORD flags) {
    DWORD locked[2] = {0, 0};
    SLOT(CALL4, tex, TEXTURE8_LOCK_RECT)(tex, 0, (DWORD)locked, 0, flags);
    SLOT(CALL1, tex, TEXTURE8_UNLOCK_RECT)(tex, 0);
}

static void scenes(void) {
    static const DWORD rects[5][4] = {{0, 0, 4, 4}, {1, 1, 2, 2}, {2, 2, 3, 3}, {3, 3, 5, 5}, {5, 5, 7, 7}};
    void *tex;
    DWORD i;

    tex = drawn();
    paint(tex, 1, NULL, 4, BLUE);
    show(" lock1", tex, 4.0f);
    SLOT(CALL0, tex, TEXTURE8_PRE_LOAD)(tex);
    show(" preload", tex, 4.0f);
    line(" discard", call1(DEVICE8_RESOURCE_MANAGER_DISCARD_BYTES, 0));
    show(" discarded", tex, 4.0f);

    tex = texture(2, MANAGED_POOL);
    paint(tex, 0, NULL, 8, RED);
    paint(tex, 1, NULL, 4, RED);
    SLOT(CALL0, tex, TEXTURE8_PRE_LOAD)(tex);
    paint(tex, 1, NULL, 4, BLUE);
    show(" preloaded", tex, 4.0f);

    tex = drawn();
    paint(tex, 1, NULL, 4, BLUE);
    SLOT(CALL1, tex, TEXTURE8_SET_LOD)(tex, 1);
    show(" lod1", tex, 4.0f);
    SLOT(CALL1, tex, TEXTURE8_SET_LOD)(tex, 0);
    show(" lod0", tex, 4.0f);

    tex = drawn();
    paint(tex, 1, NULL, 4, BLUE);
    lock_with(tex, 0x10);
    show(" readonly", tex, 4.0f);
    lock_with(tex, 0x8000);
    show(" noupdate", tex, 4.0f);
    lock_with(tex, 0);
    show(" whole", tex, 4.0f);

    for (i = 0; i < 5; i++) {
        tex = drawn();
        paint(tex, 1, NULL, 4, BLUE);
        line("rect", SLOT(CALL1, tex, TEXTURE8_ADD_DIRTY_RECT)(tex, (DWORD)rects[i]));
        show(" part", tex, 4.0f);
        paint(tex, 1, NULL, 4, GREEN);
        show(" again", tex, 4.0f);
    }

    /* 二段目を Lock した後の段 0 の Lock の次に、描く前にもう一度二段目を Lock する。 */
    tex = drawn();
    lock_with(tex, 0);
    paint(tex, 1, NULL, 4, BLUE);
    show(" later", tex, 4.0f);
}

static void paint_face(void *tex, DWORD level, DWORD side, DWORD color) {
    DWORD locked[2] = {0, 0};
    DWORD x, y;
    SLOT(CALL5, tex, CUBETEXTURE8_LOCK_RECT)(tex, 0, level, (DWORD)locked, 0, 0);
    for (y = 0; y < side; y++) {
        DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
        for (x = 0; x < side; x++) {
            row[x] = color;
        }
    }
    SLOT(CALL2, tex, CUBETEXTURE8_UNLOCK_RECT)(tex, 0, level);
}

/* +x の面を一辺 4 の四角に描く。D3DFVF_XYZRHW | D3DFVF_TEX1 | D3DFVF_TEXCOORDSIZE3(0)。 */
static void show_face(const char *name, void *tex) {
    DWORD list[4 * 7];
    DWORD locked[2] = {0, 0};
    DWORD seen[4];
    DWORD i;
    DWORD hr;
    for (i = 0; i < 4; i++) {
        DWORD *into = list + i * 7;
        float right = i & 1 ? 1.0f : 0.0f;
        float low = i & 2 ? 1.0f : 0.0f;
        into[0] = bits(right * 4.0f - 0.5f);
        into[1] = bits(low * 4.0f - 0.5f);
        into[2] = bits(0.5f);
        into[3] = ONE;
        into[4] = ONE;
        into[5] = bits(1.0f - 2.0f * low);
        into[6] = bits(1.0f - 2.0f * right);
    }
    call1(DEVICE8_SET_VERTEX_SHADER, 0x10104u);
    hr = clear(1, 0, ONE, 0);
    hr |= call2(DEVICE8_SET_TEXTURE, 0, (DWORD)tex);
    call0(DEVICE8_BEGIN_SCENE);
    hr |= draw_up(5, 2, list, 7);
    call0(DEVICE8_END_SCENE);
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    call1(DEVICE8_SET_VERTEX_SHADER, FORM);
    SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10);
    for (i = 0; i < 4; i++) {
        seen[i] = ((const DWORD *)(locked[1] + (i & 2 ? 3 : 1) * locked[0]))[i & 1 ? 3 : 1];
    }
    SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
    d3d_words(name, hr, seen, 4);
}

static void cube(void) {
    void *tex = NULL;
    SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, 8, 2, 0, D3DFMT_A8R8G8B8, MANAGED_POOL, (DWORD)&tex);
    paint_face(tex, 0, 8, RED);
    paint_face(tex, 1, 4, RED);
    show_face(" cube", tex);
    paint_face(tex, 1, 4, BLUE);
    show_face(" cube.lock1", tex);
    paint_face(tex, 0, 8, RED);
    show_face(" cube.top", tex);
}

void entry(void) {
    DWORD hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8managed");
    hr = aim(D3DFMT_X8R8G8B8, NULL);
    line("aim", hr);
    call1(DEVICE8_SET_VERTEX_SHADER, FORM);
    render(137, 0);
    render(22, 1);
    stage(0, 1, 2);
    stage(0, 2, 2);
    stage(0, 16, 1);
    stage(0, 17, 1);
    stage(0, 18, 1);
    scenes();
    cube();
    put("d3d8managed: end\r\n");
    ExitProcess(42);
}
