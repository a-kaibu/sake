/*
 * MANAGED の立体テクスチャ、離れた二つの書き換えた所、Reset の後を測る Direct3D 8 のゲスト。
 * 二段目を描いた四つの区画の画素を書く。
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

static void *volume_made(void) {
    void *tex = NULL;
    SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, 8, 8, 8, 2, 0, D3DFMT_A8R8G8B8, MANAGED_POOL, (DWORD)&tex);
    return tex;
}

static void paint_box(void *tex, DWORD level, DWORD side, DWORD color) {
    DWORD locked[3] = {0, 0, 0};
    DWORD x, y, z;
    SLOT(CALL4, tex, VOLUMETEXTURE8_LOCK_BOX)(tex, level, (DWORD)locked, 0, 0);
    for (z = 0; z < side; z++) {
        for (y = 0; y < side; y++) {
            DWORD *row = (DWORD *)(locked[2] + z * locked[1] + y * locked[0]);
            for (x = 0; x < side; x++) {
                row[x] = color;
            }
        }
    }
    SLOT(CALL1, tex, VOLUMETEXTURE8_UNLOCK_BOX)(tex, level);
}

/* 奥行き 0.5 で一辺 4 の四角に描く。 */
static void show_volume(const char *name, void *tex) {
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
        into[4] = bits(right);
        into[5] = bits(low);
        into[6] = bits(0.5f);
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

static void volumes(void) {
    void *tex = volume_made();
    DWORD locked[3] = {0, 0, 0};
    paint_box(tex, 0, 8, RED);
    paint_box(tex, 1, 4, RED);
    show_volume(" volume", tex);
    paint_box(tex, 1, 4, BLUE);
    show_volume(" volume.lock1", tex);
    SLOT(CALL4, tex, VOLUMETEXTURE8_LOCK_BOX)(tex, 0, (DWORD)locked, 0, 0);
    SLOT(CALL1, tex, VOLUMETEXTURE8_UNLOCK_BOX)(tex, 0);
    show_volume(" volume.top", tex);
}

static void apart(void) {
    static const DWORD rects[2][4] = {{0, 0, 2, 2}, {6, 6, 8, 8}};
    void *tex = drawn();
    paint(tex, 1, NULL, 4, BLUE);
    line("rect", SLOT(CALL1, tex, TEXTURE8_ADD_DIRTY_RECT)(tex, (DWORD)rects[0]));
    line("rect", SLOT(CALL1, tex, TEXTURE8_ADD_DIRTY_RECT)(tex, (DWORD)rects[1]));
    show(" apart", tex, 4.0f);
}

static void states(void) {
    render(137, 0);
    render(22, 1);
    stage(0, 1, 2);
    stage(0, 2, 2);
    stage(0, 16, 1);
    stage(0, 17, 1);
    stage(0, 18, 1);
    call1(DEVICE8_SET_VERTEX_SHADER, FORM);
}

static void reset(void) {
    DWORD words[PRESENT8_WORDS];
    void *back = NULL;
    void *tex = drawn();
    paint(tex, 1, NULL, 4, BLUE);
    call3(DEVICE8_GET_BACK_BUFFER, 0, 0, (DWORD)&back);
    line("back", call2(DEVICE8_SET_RENDER_TARGET, (DWORD)back, 0));
    SLOT(CALL0, back, 2)(back);
    SLOT(CALL0, target, 2)(target);
    d3d_fill(words, PRESENT8_WORDS, 0);
    words[0] = 320;
    words[1] = 240;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = 1;
    words[5] = 1;
    words[7] = 1;
    line("reset", call1(DEVICE8_RESET, (DWORD)words));
    line("aim", aim(D3DFMT_X8R8G8B8, NULL));
    states();
    show(" after", tex, 4.0f);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8managed2");
    line("aim", aim(D3DFMT_X8R8G8B8, NULL));
    states();
    apart();
    volumes();
    reset();
    put("d3d8managed2: end\r\n");
    ExitProcess(42);
}
