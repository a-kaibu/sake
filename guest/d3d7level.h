/*
 * Direct3D 7 のソフトウェアの装置の、段のあるテクスチャを測る検査の共通の部品。
 */
#ifndef SAKE_GUEST_D3D7LEVEL_H
#define SAKE_GUEST_D3D7LEVEL_H

#include "d3d7soft.h"

#define LEVELS 9

static struct corner corners[4];

static HRESULT stage(DWORD index, DWORD value) {
    return ((STAGE)SLOT(soft_device, 37))(soft_device, 0, index, value);
}

static void use(void *surface) {
    ((CALL3)SLOT(soft_device, 35))(soft_device, 0, surface);
}

static void corner(DWORD index, float x, float y, float rhw, float u, float v) {
    struct corner *at = &corners[index];
    at->x = x;
    at->y = y;
    at->z = 0.5f;
    at->rhw = rhw;
    at->diffuse = 0xffffffffu;
    at->specular = 0xff000000u;
    at->u = u;
    at->v = v;
}

/* 段の `k` 番目を、番号の分かる一色で塗った面。赤は番号の 28 倍、緑は奇数の段だけ 255。 */
static void open_levels(void *chain[LEVELS], DWORD count, DWORD wide, DWORD high) {
    static const DWORD NEXT[4] = {TEXTURE | MIPMAP, 0, 0, 0};
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT | HAS_LEVELS, 0, 0, 0, {TEXTURE | MIPMAP | COMPLEX | SYSTEM, 0, 0, 0}, {0x40, 0, 32, 0xff0000, 0xff00, 0xff, 0}};
    DWORD i;
    DWORD x;
    DWORD y;
    wanted.width = wide;
    wanted.height = high;
    wanted.count = count;
    word("levels", (DWORD)make(0, &wanted, &chain[0]));
    for (i = 0; i < count; i++) {
        BYTE *pixels = open_pixels(chain[i]);
        DWORD across = got[3];
        DWORD down = got[2];
        for (y = 0; y < down; y++) {
            DWORD *row = (DWORD *)(void *)(pixels + y * got[4]);
            for (x = 0; x < across; x++) {
                row[x] = (i * 28) << 16 | (i % 2 != 0 ? 0xff00u : 0);
            }
        }
        close_pixels(chain[i]);
        if (i + 1 < count) {
            ((CALL3)SLOT(chain[i], 12))(chain[i], NEXT, (void *)&chain[i + 1]);
        }
    }
    put("\r\n");
}

static void close_levels(void *chain[LEVELS], DWORD count) {
    DWORD i;
    for (i = count; i-- > 0;) {
        release(chain[i]);
    }
}

/* 左上が (x, y) の、遠近のある四角。`which` で形、`scale` で段の深さ。 */
static void deep_at(float x, float y, DWORD which, float side, float scale) {
    static const float SHAPES[6][12] = {
        /* rhw ×4、u ×4、v ×4 */
        {1.0f, 0.5f, 0.25f, 1.0f, 0.0f, 1.0f, 0.0f, 1.0f, 0.0f, 0.0f, 1.0f, 1.0f},
        {1.0f, 0.1f, 1.0f, 0.1f, 0.0f, 1.0f, 0.0f, 1.0f, 0.0f, 0.0f, 1.0f, 1.0f},
        {1.0f, 1.0f, 0.1f, 0.1f, 0.0f, 1.0f, 0.0f, 1.0f, 0.0f, 0.0f, 1.0f, 1.0f},
        {0.05f, 1.0f, 0.05f, 1.0f, 1.0f, 0.0f, 1.0f, 0.0f, 0.0f, 0.0f, 1.0f, 1.0f},
        {0.3f, 1.0f, 0.7f, 0.2f, 0.0f, 1.0f, -0.5f, 2.0f, 0.0f, 0.3f, 1.0f, 1.0f},
        {1.0f, 0.02f, 0.5f, 0.02f, 0.0f, 1.0f, 0.0f, 1.0f, 0.0f, 0.5f, 0.0f, 0.5f},
    };
    const float *shape = SHAPES[which];
    DWORD i;
    for (i = 0; i < 4; i++) {
        corner(i, x + (i % 2 != 0 ? side : 0.0f), y + (i / 2 != 0 ? side : 0.0f), shape[i], shape[4 + i] * scale, shape[8 + i] * scale);
    }
}

#endif
