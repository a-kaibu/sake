/* 凹凸の段の次の段が立方体か体積のテクスチャを読む描画を測る Direct3D 8 のゲスト。 */
#define SCENE_DUMP
#include "d3d8dev.h"

/* D3DFVF_XYZRHW | D3DFVF_TEX2 | D3DFVF_TEXCOORDSIZE3(1)。 */
#define BUMPED 0x40204u

static void *plain;

/* 面ごとに赤が、テクセルの位置で緑と青が違う色。小さい段では緑が段の番号で、青は市松。 */
static void fill(void *cube, DWORD edge, DWORD levels, int by_level) {
    DWORD locked[2];
    DWORD face, level, x, y;
    for (face = 0; face < 6; face++) {
        for (level = 0; level < levels; level++) {
            DWORD side = edge >> level;
            if (SLOT(CALL5, cube, CUBETEXTURE8_LOCK_RECT)(cube, face, level, (DWORD)locked, 0, 0) != 0) {
                line("lock", face);
                return;
            }
            for (y = 0; y < side; y++) {
                DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
                for (x = 0; x < side; x++) {
                    DWORD green = by_level ? level * 50 : x * 32 + 5;
                    DWORD blue = by_level ? ((x ^ y) & 1) * 255 : y * 32 + 9;
                    row[x] = 0xFF000000u | ((face * 40 + 20) << 16) | (green << 8) | blue;
                }
            }
            SLOT(CALL2, cube, CUBETEXTURE8_UNLOCK_RECT)(cube, face, level);
        }
    }
}

static void *bumps[2];
static void *volume;

/* `format` の 8x8 の乱数の凹凸テクスチャ。 */
static void *bump_of(DWORD format, DWORD bytes) {
    void *made = 0;
    DWORD locked[2];
    DWORD x, y;
    line("bump", SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 1, 0, format, 1, (DWORD)&made));
    SLOT(CALL4, made, TEXTURE8_LOCK_RECT)(made, 0, (DWORD)locked, 0, 0);
    for (y = 0; y < 8; y++) {
        for (x = 0; x < 8 * bytes / 4; x++) {
            ((DWORD *)(locked[1] + y * locked[0]))[x] = word();
        }
    }
    SLOT(CALL1, made, TEXTURE8_UNLOCK_RECT)(made, 0);
    return made;
}

static void make_volume(void) {
    DWORD locked[3];
    DWORD x, y, z;
    line("volume", SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, 8, 8, 8, 1, 0, 21, 1, (DWORD)&volume));
    SLOT(CALL4, volume, VOLUMETEXTURE8_LOCK_BOX)(volume, 0, (DWORD)locked, 0, 0);
    for (z = 0; z < 8; z++) {
        for (y = 0; y < 8; y++) {
            for (x = 0; x < 8; x++) {
                ((DWORD *)(locked[2] + z * locked[1] + y * locked[0]))[x] = word() | 0xFF000000u;
            }
        }
    }
    SLOT(CALL1, volume, VOLUMETEXTURE8_UNLOCK_BOX)(volume, 0);
}

static void shown(DWORD number, const float rhw[4]) {
    static const float places[4][3] = {{-0.9f, 0.7f, 1.0f}, {1.3f, 0.6f, 0.45f}, {-0.8f, -0.7f, 0.93f}, {1.1f, -0.73f, 0.31f}};
    const float low = -0.5f;
    const float high = (float)SIDE - 0.5f;
    DWORD list[4 * 9];
    DWORD i, k;
    for (i = 0; i < 4; i++) {
        list[9 * i] = bits((i & 1) ? high : low);
        list[9 * i + 1] = bits((i & 2) ? high : low);
        list[9 * i + 2] = bits(0.5f);
        list[9 * i + 3] = bits(rhw[i]);
        list[9 * i + 4] = bits((i & 1) ? 1.7f : 0.1f);
        list[9 * i + 5] = bits((i & 2) ? 1.3f : 0.05f);
        for (k = 0; k < 3; k++) {
            list[9 * i + 6 + k] = bits(places[i][k]);
        }
    }
    clear(1, 0xFF000000u, ONE, 0);
    call0(DEVICE8_BEGIN_SCENE);
    draw_up(5, 2, list, 9);
    call0(DEVICE8_END_SCENE);
    picture("scene", number, 0);
}

void entry(void) {
    static const float matrices[3][4] = {{0.25f, 0.0f, 0.0f, 0.25f}, {0.7f, -0.3f, 0.45f, 0.9f}, {-1.3f, 0.6f, 0.2f, -0.8f}};
    static const float level[4] = {1.0f, 1.0f, 1.0f, 1.0f};
    static const float deep[4] = {1.0f, 0.3f, 0.6f, 0.2f};
    DWORD filter, m, kind, k, number = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8bumpcube");
    line("aim", aim(21, NULL));
    render(7, 0);
    render(22, 1);
    render(137, 0);
    line("create", SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, 8, 1, 0, 21, 1, (DWORD)&plain));
    fill(plain, 8, 1, 0);
    make_volume();
    bumps[0] = bump_of(60, 2);
    bumps[1] = bump_of(63, 4);
    call1(DEVICE8_SET_VERTEX_SHADER, BUMPED);
    stage(0, 2, 2);
    stage(0, 3, 1);
    stage(1, 1, 2);
    stage(1, 2, 2);
    stage(1, 11, 1);
    stage(1, 13, 3);
    stage(1, 14, 3);
    stage(1, 25, 3);
    for (kind = 0; kind < 2; kind++) {
        call2(DEVICE8_SET_TEXTURE, 1, (DWORD)(kind == 0 ? plain : volume));
        for (m = 0; m < 3; m++) {
            for (k = 0; k < 4; k++) {
                stage(0, 7 + k, bits(matrices[m][k]));
            }
            stage(0, 22, bits(0.8f));
            stage(0, 23, bits(0.15f));
            for (filter = 1; filter <= 2; filter++) {
                stage(1, 16, filter);
                stage(1, 17, filter);
                for (k = 0; k < 2; k++) {
                    stage(0, 1, 22 + k);
                    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)bumps[k]);
                    shown(number++, level);
                    shown(number++, deep);
                }
            }
        }
    }
    put("d3d8bumpcube: end\r\n");
    ExitProcess(42);
}
