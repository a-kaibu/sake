/*
 * 立方体と体積のテクスチャの座標を、最後の成分で割る段の旗 (D3DTTFF_PROJECTED) で描いて測る Direct3D 8 のゲスト。
 */
#define SCENE_DUMP
#include "d3d8dev.h"

static void *cube;
static void *volume;
static void *flat;

/* 面ごとに赤が、テクセルの位置で緑と青が違う色。 */
static void fill_cube(void) {
    DWORD locked[2];
    DWORD face, x, y;
    for (face = 0; face < 6; face++) {
        SLOT(CALL5, cube, CUBETEXTURE8_LOCK_RECT)(cube, face, 0, (DWORD)locked, 0, 0);
        for (y = 0; y < 8; y++) {
            DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
            for (x = 0; x < 8; x++) {
                row[x] = 0xFF000000u | ((face * 40 + 20) << 16) | ((x * 32 + 5) << 8) | (y * 32 + 9);
            }
        }
        SLOT(CALL2, cube, CUBETEXTURE8_UNLOCK_RECT)(cube, face, 0);
    }
}

static void fill_volume(void) {
    DWORD box[3];
    DWORD x, y, z;
    SLOT(CALL4, volume, VOLUMETEXTURE8_LOCK_BOX)(volume, 0, (DWORD)box, 0, 0);
    for (z = 0; z < 4; z++) {
        for (y = 0; y < 4; y++) {
            DWORD *row = (DWORD *)(box[2] + z * box[1] + y * box[0]);
            for (x = 0; x < 4; x++) {
                row[x] = 0xFF000000u | ((x * 60 + 30) << 16) | ((y * 60 + 40) << 8) | (z * 60 + 50);
            }
        }
    }
    SLOT(CALL1, volume, VOLUMETEXTURE8_UNLOCK_BOX)(volume, 0);
}

static void fill_flat(void) {
    DWORD locked[2];
    DWORD x, y;
    SLOT(CALL4, flat, TEXTURE8_LOCK_RECT)(flat, 0, (DWORD)locked, 0, 0);
    for (y = 0; y < 8; y++) {
        DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
        for (x = 0; x < 8; x++) {
            row[x] = 0xFF000000u | ((x * 32 + 5) << 16) | ((y * 32 + 9) << 8) | 0x55;
        }
    }
    SLOT(CALL1, flat, TEXTURE8_UNLOCK_RECT)(flat, 0);
}

/* 四隅の座標 `corners` の四角を、変換の前 (`placed` が 0) か変換済みの頂点で描いて書き出す。 */
static void shown(DWORD number, DWORD placed, DWORD parts, const float corners[4][4]) {
    static const float spots[4][2] = {{-1.0f, 1.0f}, {1.0f, 1.0f}, {-1.0f, -1.0f}, {1.0f, -1.0f}};
    const float low = -0.5f;
    const float high = (float)SIDE - 0.5f;
    DWORD list[4 * 8];
    DWORD i, k, at = 0;
    for (i = 0; i < 4; i++) {
        if (placed) {
            list[at++] = bits((i & 1) ? high : low);
            list[at++] = bits((i & 2) ? high : low);
            list[at++] = bits(0.5f);
            list[at++] = ONE;
        } else {
            list[at++] = bits(spots[i][0]);
            list[at++] = bits(spots[i][1]);
            list[at++] = bits(0.5f);
        }
        for (k = 0; k < parts; k++) {
            list[at++] = bits(corners[i][k]);
        }
    }
    /* D3DFVF_XYZ か XYZRHW と、`parts` 個の成分の座標の組一つ (D3DFVF_TEXCOORDSIZE*)。 */
    call1(DEVICE8_SET_VERTEX_SHADER, (placed ? 0x104u : 0x102u) | (parts == 2 ? 0 : parts == 3 ? 0x10000u : 0x20000u));
    clear(1, 0xFF000000u, ONE, 0);
    call0(DEVICE8_BEGIN_SCENE);
    draw_up(5, 2, list, at / 4);
    call0(DEVICE8_END_SCENE);
    picture("scene", number, 0);
}

void entry(void) {
    /* どの画素も面と画素の境目に乗らない値。 */
    static const float wide[4][4] = {
        {-1.83f, 0.71f, 1.13f, 1.37f},
        {1.91f, 0.57f, 0.93f, 0.61f},
        {-0.47f, -1.79f, 1.07f, 2.13f},
        {0.59f, -1.61f, 1.87f, 1.19f},
    };
    static const float within[4][4] = {
        {0.07f, 0.11f, 0.53f, 0.83f},
        {1.93f, 0.13f, 1.31f, 1.71f},
        {0.17f, 1.77f, 0.89f, 1.43f},
        {1.61f, 1.89f, 2.21f, 2.29f},
    };
    static const float negative[4][4] = {
        {-0.571f, 0.413f, 0.829f, -1.171f},
        {0.937f, 0.271f, -0.733f, -0.913f},
        {-0.311f, -0.793f, -1.073f, 1.231f},
        {0.493f, -0.617f, 0.871f, 0.793f},
    };
    static const DWORD flags[] = {0x102, 0x103, 0x104, 0x3, 0x4};
    DWORD kind, placed, i, number = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8solidproj");
    line("aim", aim(21, NULL));
    render(7, 0);
    render(22, 1);
    render(137, 0);
    stage(0, 1, 2);
    stage(0, 2, 2);
    stage(0, 16, 1);
    stage(0, 17, 1);
    stage(0, 13, 3);
    stage(0, 14, 3);
    stage(0, 25, 3);
    line("create", SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, 8, 1, 0, 21, 1, (DWORD)&cube));
    line("create", SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, 4, 4, 4, 1, 0, 21, 1, (DWORD)&volume));
    line("create", SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 1, 0, 21, 1, (DWORD)&flat));
    fill_flat();
    fill_cube();
    fill_volume();
#ifndef SHORT
    for (kind = 0; kind < 3; kind++) {
        call2(DEVICE8_SET_TEXTURE, 0, (DWORD)(kind == 0 ? cube : kind == 1 ? volume : flat));
        for (placed = 0; placed < 2; placed++) {
            for (i = 0; i < COUNT(flags); i++) {
                stage(0, 24, flags[i]);
                shown(number++, placed, 4, kind == 0 ? wide : within);
                shown(number++, placed, 4, negative);
            }
        }
    }
#else
    /* 成分の足りない組の変換済みの頂点。場面の番号は d3d8solidproj の続き。 */
    (void)placed;
    number = 60;
    for (kind = 0; kind < 3; kind++) {
        DWORD parts;
        call2(DEVICE8_SET_TEXTURE, 0, (DWORD)(kind == 0 ? cube : kind == 1 ? volume : flat));
        for (parts = 2; parts <= 3; parts++) {
            for (i = 0; i < 3; i++) {
                stage(0, 24, flags[i]);
                shown(number++, 1, parts, kind == 0 ? wide : within);
                shown(number++, 1, parts, negative);
            }
        }
    }
#endif
    put("d3d8solidproj: end\r\n");
    ExitProcess(42);
}
