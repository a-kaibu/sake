/*
 * 頂点ごとに違う深度・テクスチャの座標・rhw・鏡面の色・霧の図形を描いて、画素を書き出す部品 (d3d7slope.c・d3d7mmx.c)。
 */
#ifndef SAKE_GUEST_D3D7MIX_H
#define SAKE_GUEST_D3D7MIX_H

#include "d3d7soft.h"

#define SIDE 16
#define TEXELS 256

struct figure {
    const char *name;
    float at[3][2];
};

static const struct figure FIGURES[] = {
    {"right", {{1.0f, 1.0f}, {14.0f, 1.0f}, {1.0f, 14.0f}}}, {"slanted", {{2.25f, 1.5f}, {14.5f, 5.125f}, {5.0625f, 13.75f}}}, {"turned", {{12.375f, 14.25f}, {1.1875f, 9.5f}, {9.0f, 0.625f}}}, {"narrow", {{0.5f, 7.0f}, {15.3125f, 6.25f}, {14.875f, 8.4375f}}},
};
#define FIGURE_COUNT (sizeof FIGURES / sizeof FIGURES[0])

/* 三角形・線 (前の二つの頂点)・点だけの三角形。 */
static const char *const SHAPES[3] = {"solid", "line", "points"};

struct mix {
    const char *name;
    DWORD deep;
    float z[3];
    float rhw[3];
    DWORD specular[3];
    float uv[3][2];
    /* 塗り方: 1 鏡面、2 頂点の霧、4 テクスチャ、8 ディザ。表の霧は種類 (1 指数、2 指数の二乗、3 線形) を 4 ビット上げたもの。 */
    DWORD use;
};

#define ONES {1.0f, 1.0f, 1.0f}
#define HALVES {0.5f, 0.5f, 0.5f}
#define NO_COLOR {0, 0, 0}
#define NO_TEXEL {{0.0f, 0.0f}, {0.0f, 0.0f}, {0.0f, 0.0f}}

static const struct mix MIXES[] = {
    {"z16", 16, {0.1f, 0.7f, 0.35f}, ONES, NO_COLOR, NO_TEXEL, 0},
    {"z16/full", 16, {0.0f, 1.0f, 0.5f}, ONES, NO_COLOR, NO_TEXEL, 0},
    {"z32", 32, {0.1f, 0.7f, 0.35f}, ONES, NO_COLOR, NO_TEXEL, 0},
    {"z32/rhw", 32, {0.1f, 0.7f, 0.35f}, {1.0f, 0.25f, 2.0f}, NO_COLOR, NO_TEXEL, 0},
    {"specular", 0, HALVES, ONES, {0x00102030u, 0x00c08040u, 0x000040e0u}, NO_TEXEL, 1},
    {"fog", 0, HALVES, ONES, {0x20000000u, 0xe0000000u, 0x80000000u}, NO_TEXEL, 2},
    {"specular/fog", 0, HALVES, ONES, {0x20102030u, 0xe0c08040u, 0x800040e0u}, NO_TEXEL, 3},
    {"fog/exp", 0, {0.1f, 0.9f, 0.4f}, ONES, NO_COLOR, NO_TEXEL, 0x10},
    {"fog/exp2", 0, {0.1f, 0.9f, 0.4f}, ONES, NO_COLOR, NO_TEXEL, 0x20},
    {"fog/linear", 0, {0.1f, 0.9f, 0.4f}, ONES, NO_COLOR, NO_TEXEL, 0x30},
    {"fog/linear/rhw", 0, {0.1f, 0.9f, 0.4f}, {1.0f, 0.25f, 2.0f}, NO_COLOR, NO_TEXEL, 0x30},
    {"texture", 0, HALVES, ONES, NO_COLOR, {{0.05f, 0.1f}, {0.9f, 0.3f}, {0.25f, 0.8f}}, 4},
    {"texture/rhw", 0, HALVES, {1.0f, 0.25f, 2.0f}, NO_COLOR, {{0.05f, 0.1f}, {0.9f, 0.3f}, {0.25f, 0.8f}}, 4},
    {"texture/wrap", 0, HALVES, ONES, NO_COLOR, {{-0.7f, 0.1f}, {1.9f, 0.3f}, {0.25f, 2.6f}}, 4},
    {"specular/dither", 0, HALVES, ONES, {0x00102030u, 0x00c08040u, 0x000040e0u}, NO_TEXEL, 9},
};
#define MIX_COUNT (sizeof MIXES / sizeof MIXES[0])

static const DWORD COLORS[3] = {0xff203040u, 0xff80a010u, 0xff1050c0u};

static void *ramp(void) {
    void *texture = made(&SOFT_COLOR, TEXTURE | SYSTEM, TEXELS, TEXELS);
    BYTE *pixels = open_pixels(texture);
    DWORD x;
    DWORD y;
    for (y = 0; y < TEXELS; y++) {
        DWORD *row = (DWORD *)(pixels + y * got[4]);
        for (x = 0; x < TEXELS; x++) {
            row[x] = 0x00aa0000u | y << 8 | x;
        }
    }
    close_pixels(texture);
    return texture;
}

static void draw_of(const struct mix *mix, const struct figure *figure, DWORD shape) {
    struct corner corners[3];
    DWORD i;
    for (i = 0; i < 3; i++) {
        corners[i].x = figure->at[i][0];
        corners[i].y = figure->at[i][1];
        corners[i].z = mix->z[i];
        corners[i].rhw = mix->rhw[i];
        corners[i].diffuse = COLORS[i];
        corners[i].specular = mix->specular[i];
        corners[i].u = mix->uv[i][0];
        corners[i].v = mix->uv[i][1];
    }
    set(8, shape == 2 ? 1 : 3);
    put(mix->name);
    put(" ");
    put(figure->name);
    put(" ");
    put(SHAPES[shape]);
    word("hr", (DWORD)soft_draw(shape == 1 ? LINES : TRIANGLES, corners, shape == 1 ? 2 : 3));
    if (mix->deep != 0) {
        soft_dump(soft_depth, SIDE, mix->deep / 8, mix->deep == 32 ? 0xffffffffu : 0xffffu);
    } else {
        soft_dump(soft_target, SIDE, 4, EMPTY);
    }
    put("\r\n");
}

static void mix_of(const struct mix *mix, void *texture) {
    static const float ENDS[3] = {0.0f, 1.0f, 1.5f};
    const DWORD *ends = (const DWORD *)ENDS;
    DWORD figure;
    DWORD shape;
    soft_open(SIDE, mix->deep);
    set(29, mix->use & 1);
    set(28, (mix->use & 0x32) != 0);
    set(34, 0x00e01080u);
    set(35, mix->use >> 4);
    set(36, ends[0]);
    set(37, ends[1]);
    set(38, ends[2]);
    set(26, (mix->use & 8) != 0);
    if ((mix->use & 4) != 0) {
        ((STAGE)SLOT(soft_device, 37))(soft_device, 0, 1, 2);
        ((CALL3)SLOT(soft_device, 35))(soft_device, 0, texture);
    }
    for (figure = 0; figure < FIGURE_COUNT; figure++) {
        for (shape = 0; shape < 3; shape++) {
            draw_of(mix, &FIGURES[figure], shape);
        }
    }
    if ((mix->use & 4) != 0) {
        ((CALL3)SLOT(soft_device, 35))(soft_device, 0, NULL);
    }
    soft_close();
}

static void mixes(void) {
    void *texture = ramp();
    DWORD i;
    for (i = 0; i < MIX_COUNT; i++) {
        mix_of(&MIXES[i], texture);
    }
    release(texture);
}

#endif
