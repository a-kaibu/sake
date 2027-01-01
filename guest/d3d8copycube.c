/*
 * 立方体のテクスチャの面への CopyRects の後の UpdateTexture と描画、SCRATCH の段への CopyRects を測る Direct3D 8 のゲスト。
 */
#include "d3d8dev.h"

#define RED 0xFFFF0000u
#define GREEN 0xFF00FF00u
#define BLUE 0xFF0000FFu
#define DEFAULT_POOL 0u
#define MANAGED_POOL 1u
#define SYSTEM_POOL 2u
#define SCRATCH_POOL 3u
#define NO_DIRTY_UPDATE 0x8000u
#define FORM 0x104u

static void *cube(DWORD pool) {
    void *made = NULL;
    SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, 8, 2, 0, D3DFMT_A8R8G8B8, pool, (DWORD)&made);
    return made;
}

static void fill(void *tex, DWORD face, DWORD level, DWORD color, DWORD flags) {
    DWORD locked[2] = {0, 0};
    DWORD side = 8u >> level;
    DWORD x, y;
    SLOT(CALL5, tex, CUBETEXTURE8_LOCK_RECT)(tex, face, level, (DWORD)locked, 0, flags);
    for (y = 0; y < side; y++) {
        DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
        for (x = 0; x < side; x++) {
            row[x] = color;
        }
    }
    SLOT(CALL2, tex, CUBETEXTURE8_UNLOCK_RECT)(tex, face, level);
}

static void *faces(DWORD pool, DWORD color) {
    void *tex = cube(pool);
    DWORD face, level;
    for (face = 0; face < 6; face++) {
        for (level = 0; level < 2; level++) {
            fill(tex, face, level, color, 0);
        }
    }
    return tex;
}

static void *image(DWORD side, DWORD color) {
    void *made = NULL;
    DWORD locked[2] = {0, 0};
    DWORD x, y;
    SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, side, side, D3DFMT_A8R8G8B8, (DWORD)&made);
    SLOT(CALL3, made, SURFACE8_LOCK_RECT)(made, (DWORD)locked, 0, 0);
    for (y = 0; y < side; y++) {
        DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
        for (x = 0; x < side; x++) {
            row[x] = color;
        }
    }
    SLOT(CALL0, made, SURFACE8_UNLOCK_RECT)(made);
    return made;
}

/* `tex` の面 `face` の段 `level` の左上 2x2 に `color` を写す。 */
static void copy_into(void *tex, DWORD face, DWORD level, DWORD color) {
    static const DWORD rect[4] = {0, 0, 2, 2};
    void *surface = NULL;
    void *from = image(8, color);
    DWORD hr = SLOT(CALL3, tex, CUBETEXTURE8_GET_CUBE_MAP_SURFACE)(tex, face, level, (DWORD)&surface);
    hr |= SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)from, (DWORD)rect, 1, (DWORD)surface, 0);
    line("copied", hr);
    SLOT(CALL0, surface, 2)(surface);
    SLOT(CALL0, from, 2)(from);
}

/* 面 `face` の段 `level` を面へ写して、左上と右下の画素を書く。 */
static void peek(const char *name, void *tex, DWORD face, DWORD level) {
    DWORD side = 8u >> level;
    void *surface = NULL;
    void *into = NULL;
    DWORD locked[2] = {0, 0};
    DWORD seen[2] = {0, 0};
    DWORD hr;
    SLOT(CALL3, tex, CUBETEXTURE8_GET_CUBE_MAP_SURFACE)(tex, face, level, (DWORD)&surface);
    SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, side, side, D3DFMT_A8R8G8B8, (DWORD)&into);
    hr = SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)surface, 0, 0, (DWORD)into, 0);
    if (SLOT(CALL3, into, SURFACE8_LOCK_RECT)(into, (DWORD)locked, 0, 0x10) == 0) {
        seen[0] = *(const DWORD *)locked[1];
        seen[1] = ((const DWORD *)(locked[1] + (side - 1) * locked[0]))[side - 1];
        SLOT(CALL0, into, SURFACE8_UNLOCK_RECT)(into);
    }
    d3d_words(name, hr, seen, 2);
    SLOT(CALL0, into, 2)(into);
    SLOT(CALL0, surface, 2)(surface);
}

static void update(void *from, void *into) {
    line("update", call2(DEVICE8_UPDATE_TEXTURE, (DWORD)from, (DWORD)into));
}

static void all(const char *name, void *tex) {
    peek(name, tex, 0, 0);
    peek(name, tex, 0, 1);
    peek(name, tex, 2, 0);
    peek(name, tex, 2, 1);
}

static void system_memory(void) {
    void *from = faces(SYSTEM_POOL, RED);
    void *into = cube(DEFAULT_POOL);
    update(from, into);
    all(" first", into);
    fill(from, 0, 0, GREEN, NO_DIRTY_UPDATE);
    fill(from, 2, 0, GREEN, NO_DIRTY_UPDATE);
    copy_into(from, 0, 1, BLUE);
    update(from, into);
    all(" level1", into);
    copy_into(from, 0, 0, BLUE);
    update(from, into);
    all(" level0", into);
}

/* +x の面を一辺 4 の四角に描く。D3DFVF_XYZRHW | D3DFVF_TEX1 | D3DFVF_TEXCOORDSIZE3(0)。 */
static void show(const char *name, void *tex) {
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

static void managed(void) {
    void *tex = faces(MANAGED_POOL, RED);
    show(" first", tex);
    copy_into(tex, 0, 1, BLUE);
    show(" level1", tex);
    copy_into(tex, 2, 0, BLUE);
    show(" other_face", tex);
    copy_into(tex, 0, 0, GREEN);
    show(" level0", tex);
    /* 描く前のテクスチャの小さい段への写し。 */
    tex = faces(MANAGED_POOL, RED);
    copy_into(tex, 0, 1, BLUE);
    show(" fresh", tex);
}

static void scratch(void) {
    void *tex = faces(SCRATCH_POOL, RED);
    void *flat = NULL;
    void *surface = NULL;
    DWORD level;
    copy_into(tex, 0, 0, BLUE);
    copy_into(tex, 0, 1, GREEN);
    all(" scratch", tex);
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 2, 0, D3DFMT_A8R8G8B8, SCRATCH_POOL, (DWORD)&flat);
    for (level = 0; level < 2; level++) {
        DWORD locked[2] = {0, 0};
        SLOT(CALL2, flat, TEXTURE8_GET_SURFACE_LEVEL)(flat, level, (DWORD)&surface);
        line("scratch_flat", SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)image(8u >> level, BLUE), 0, 0, (DWORD)surface, 0));
        if (SLOT(CALL3, surface, SURFACE8_LOCK_RECT)(surface, (DWORD)locked, 0, 0x10) == 0) {
            line("scratch_pixel", *(const DWORD *)locked[1]);
            SLOT(CALL0, surface, SURFACE8_UNLOCK_RECT)(surface);
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8copycube");
    line("aim", aim(D3DFMT_X8R8G8B8, NULL));
    call1(DEVICE8_SET_VERTEX_SHADER, FORM);
    render(137, 0);
    render(22, 1);
    stage(0, 1, 2);
    stage(0, 2, 2);
    stage(0, 16, 1);
    stage(0, 17, 1);
    stage(0, 18, 1);
    system_memory();
    managed();
    scratch();
    put("d3d8copycube: end\r\n");
    ExitProcess(42);
}
