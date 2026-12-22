/* Direct3D 8 の画素を乱数で測るゲスト (guest/d3d8scene.c と guest/d3d8rules.c) が共に使うテクスチャ・頂点・状態・行列。 */
#ifndef SAKE_GUEST_D3D8SCENE_H
#define SAKE_GUEST_D3D8SCENE_H

#include "d3d8dev.h"

#define TEXTURES 16u
#define MOST 6u

static void *textures[TEXTURES];

static const DWORD target_formats[] = {21, 22, 23, 24, 25, 26, 21, 22};
static const DWORD texture_formats[TEXTURES] = {21, 22, 23, 25, 26, 28, 41, 50, 51, 60, 63, 34, 0x31545844, 0x33545844, 0x35545844, 24};

static inline void make_textures(void) {
    static DWORD palette[256];
    DWORD i;
    for (i = 0; i < 256; i++) {
        palette[i] = word();
    }
    line("palette", call2(DEVICE8_SET_PALETTE_ENTRIES, 3, (DWORD)palette));
    line("palette.current", call1(DEVICE8_SET_CURRENT_TEXTURE_PALETTE, 3));
    for (i = 0; i < TEXTURES; i++) {
        DWORD w = 4u << below(3);
        DWORD h = 4u << below(3);
        DWORD form[8];
        DWORD locked[2] = {0, 0};
        DWORD rows, y, x;
        DWORD hr = SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, w, h, 1, 0, texture_formats[i], 1, (DWORD)&textures[i]);
        d3d_words("texture", hr, &texture_formats[i], 1);
        SLOT(CALL2, textures[i], TEXTURE8_GET_LEVEL_DESC)(textures[i], 0, (DWORD)form);
        SLOT(CALL4, textures[i], TEXTURE8_LOCK_RECT)(textures[i], 0, (DWORD)locked, 0, 0);
        rows = texture_formats[i] > 0xFFFF ? h / 4 : h;
        for (y = 0; y < rows; y++) {
            for (x = 0; x < form[4] / rows; x++) {
                ((BYTE *)(locked[1] + y * locked[0]))[x] = (BYTE)(word() >> 11);
            }
        }
        SLOT(CALL1, textures[i], TEXTURE8_UNLOCK_RECT)(textures[i], 0);
    }
}

/* 頂点の形: 位置 (変換済みか)、点の大きさ、色、鏡面の色、座標の組の数。 */
typedef struct {
    DWORD fvf;
    DWORD words;
} VERTEX;

static const VERTEX placed[] = {{0x44, 5}, {0x144, 7}, {0x1C4, 8}, {0x2C4, 10}, {0x244, 9}, {0x104, 6}, {0x2E4, 11}};
static const VERTEX open[] = {{0x42, 4}, {0x142, 6}, {0x1C2, 7}, {0x2C2, 9}, {0x152, 9}};

/* `count` 個の頂点を作り、`into` に続けて書く。`is_flat` なら変換済みの頂点に遠近を付けない。 */
static inline void vertices(DWORD *into, const VERTEX *form, DWORD count, int is_flat) {
    DWORD i;
    DWORD fvf = form->fvf;
    for (i = 0; i < count; i++) {
        DWORD sets = fvf >> 8;
        if ((fvf & 0xE) == 4) {
            *into++ = bits(real(16) + 12);
            *into++ = bits(real(16) + 12);
            *into++ = bits(real(0.5f) + 0.5f);
            *into++ = bits(is_flat || rare(2) ? 1.0f : real(0.75f) + 1.0f);
        } else {
            *into++ = bits(real(1.5f));
            *into++ = bits(real(1.5f));
            *into++ = bits(real(0.75f) + 0.5f);
        }
        if ((fvf & 0x10) != 0) {
            *into++ = bits(real(1));
            *into++ = bits(real(1));
            *into++ = bits(real(1));
        }
        if ((fvf & 0x20) != 0) {
            *into++ = bits(real(4) + 5);
        }
        if ((fvf & 0x40) != 0) {
            *into++ = word();
        }
        if ((fvf & 0x80) != 0) {
            *into++ = word();
        }
        while (sets-- != 0) {
            *into++ = bits(real(2));
            *into++ = bits(real(2));
        }
    }
}

typedef struct {
    DWORD state;
    DWORD usual;
    DWORD least;
    DWORD count;
} CHOICE;

/* 半分の場面では `usual`、他では `least` から `count` 個のどれか。 */
static const CHOICE choices[] = {
    {7, 1, 0, 2}, {9, 2, 1, 2}, {14, 1, 0, 2}, {15, 0, 1, 1}, {19, 2, 1, 13}, {20, 1, 1, 11}, {22, 1, 1, 3}, {23, 4, 1, 8}, {25, 8, 1, 8},
    {27, 0, 1, 1}, {29, 0, 1, 1}, {35, 0, 0, 4}, {52, 0, 1, 1}, {53, 1, 1, 8}, {54, 1, 1, 8}, {55, 1, 1, 8}, {56, 8, 1, 8}, {168, 15, 0, 16}, {171, 1, 1, 5},
};

/* どの状態も `usual` にする。 */
static inline void usual_states(void) {
    DWORD i;
    for (i = 0; i < COUNT(choices); i++) {
        render(choices[i].state, choices[i].usual);
    }
    render(28, 0);
}

static inline DWORD argument(void) {
    return below(5) | (rare(4) ? 0x10 : 0) | (rare(4) ? 0x20 : 0);
}

/* 色かアルファの演算。`first` は演算の状態の番号。 */
static inline void combine(DWORD index, DWORD first, DWORD extra) {
    static const DWORD operations[] = {2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 24, 25, 26, 4, 4, 2};
    DWORD operation = operations[below(COUNT(operations))];
    stage(index, first, first == 4 && operation >= 18 && operation <= 21 ? 4 : operation);
    stage(index, first + 1, argument());
    stage(index, first + 2, argument());
    stage(index, extra, argument());
}

static inline void matrices(void) {
    static const DWORD states[] = {2, 3, 16, 17, 18, 256};
    DWORD i, k;
    for (i = 0; i < COUNT(states); i++) {
        DWORD matrix[16];
        for (k = 0; k < 16; k++) {
            matrix[k] = bits((k % 5 == 0 ? 1.0f : 0.0f) + real(0.25f));
        }
        if (states[i] < 16 || states[i] == 256) {
            /* 奥行は手前と奥の面の間に、w は正に留める。 */
            matrix[2] = bits(real(0.015625f));
            matrix[6] = bits(real(0.015625f));
            matrix[10] = bits(0.25f);
            matrix[14] = bits(0.125f);
            matrix[3] = bits(real(0.0625f));
            matrix[7] = bits(real(0.0625f));
            matrix[11] = bits(real(states[i] == 3 ? 0.5f : 0.0625f));
            matrix[15] = ONE;
        }
        call2(DEVICE8_SET_TRANSFORM, states[i], (DWORD)matrix);
    }
}

/* `number` が、画素の規則の決まっていない絵の番号の並び `list` に無いか。並びの絵の Windows との差は docs/measured/d3d8.md にある。 */
static inline int is_settled(const DWORD *list, DWORD count, DWORD number) {
    DWORD i;
    for (i = 0; i < count; i++) {
        if (list[i] == number) {
            return 0;
        }
    }
    return 1;
}

#endif
