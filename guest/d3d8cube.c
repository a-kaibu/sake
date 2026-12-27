/* 立方体のテクスチャを 3 成分の座標で標本して描く Direct3D 8 のゲスト。 */
#define SCENE_DUMP
#include "d3d8dev.h"

/* D3DFVF_XYZRHW | D3DFVF_TEX1 | D3DFVF_TEXCOORDSIZE3(0)。 */
#define DIRECTED 0x10104u

static void *plain;
static void *layered;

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

/* 描く先の四隅の向き `corners` (左上・右上・左下・右下) と `rhw` で四角を描いて書き出す。 */
static void shown(DWORD number, const float corners[4][3], const float rhw[4]) {
    const float low = -0.5f;
    const float high = (float)SIDE - 0.5f;
    DWORD list[4 * 7];
    DWORD i;
    for (i = 0; i < 4; i++) {
        list[7 * i] = bits((i & 1) ? high : low);
        list[7 * i + 1] = bits((i & 2) ? high : low);
        list[7 * i + 2] = bits(0.5f);
        list[7 * i + 3] = bits(rhw[i]);
        list[7 * i + 4] = bits(corners[i][0]);
        list[7 * i + 5] = bits(corners[i][1]);
        list[7 * i + 6] = bits(corners[i][2]);
    }
    clear(1, 0xFF000000u, ONE, 0);
    call0(DEVICE8_BEGIN_SCENE);
    draw_up(5, 2, list, 7);
    call0(DEVICE8_END_SCENE);
    picture("scene", number, 0);
}

/* 面 `face` の、面の中の位置 (`a`, `b`) の向き。 */
static void toward(float out_of[3], DWORD face, float a, float b) {
    DWORD axis = face / 2;
    out_of[axis] = (face & 1) ? -1.0f : 1.0f;
    out_of[(axis + 1) % 3] = a;
    out_of[(axis + 2) % 3] = b;
}

/* 変換の前の座標と法線の頂点の、法線と反射の向き (D3DTSS_TCI_CAMERASPACE*) の標本。行列は単位行列。 */
static void reflected(DWORD number) {
    static const float spots[4][2] = {{-1.0f, 1.0f}, {1.0f, 1.0f}, {-1.0f, -1.0f}, {1.0f, -1.0f}};
    static const float normals[4][3] = {{-0.9f, 0.7f, -0.4f}, {0.9f, 0.6f, -0.5f}, {-0.8f, -0.7f, -0.45f}, {0.85f, -0.75f, -0.35f}};
    static const DWORD sources[3] = {0x10000u, 0x30000u, 0x20000u};
    DWORD list[4 * 6];
    DWORD i, k;
    for (i = 0; i < 4; i++) {
        list[6 * i] = bits(spots[i][0]);
        list[6 * i + 1] = bits(spots[i][1]);
        list[6 * i + 2] = bits(0.5f);
        for (k = 0; k < 3; k++) {
            list[6 * i + 3 + k] = bits(normals[i][k]);
        }
    }
    /* D3DFVF_XYZ | D3DFVF_NORMAL。 */
    call1(DEVICE8_SET_VERTEX_SHADER, 0x12u);
    for (k = 0; k < 3; k++) {
        stage(0, 11, sources[k]);
        clear(1, 0xFF000000u, ONE, 0);
        call0(DEVICE8_BEGIN_SCENE);
        line("draw", draw_up(5, 2, list, 6));
        call0(DEVICE8_END_SCENE);
        picture("scene", number + k, 0);
    }
}

/* 面 `face` の中を、端から `reach` まで渡る四角。 */
static void facing(DWORD number, DWORD face, float reach) {
    static const float level[4] = {1.0f, 1.0f, 1.0f, 1.0f};
    float corners[4][3];
    DWORD i;
    for (i = 0; i < 4; i++) {
        toward(corners[i], face, (i & 1) ? reach : -reach, (i & 2) ? reach : -reach);
    }
    shown(number, (const float (*)[3])corners, level);
}

void entry(void) {
    static const float level[4] = {1.0f, 1.0f, 1.0f, 1.0f};
    static const float deep[4] = {1.0f, 0.25f, 0.5f, 2.0f};
    static const float across[3][4][3] = {
        {{-2.0f, -0.5f, 1.0f}, {2.0f, -0.5f, 1.0f}, {-2.0f, 0.5f, 1.0f}, {2.0f, 0.5f, 1.0f}},
        {{0.3f, -2.0f, -1.0f}, {0.3f, 2.0f, -1.0f}, {-0.3f, -2.0f, -1.0f}, {-0.3f, 2.0f, -1.0f}},
        {{1.0f, 1.0f, 1.0f}, {-1.0f, 1.0f, 1.0f}, {1.0f, -1.0f, 1.0f}, {-1.0f, -1.0f, 1.0f}},
    };
    static const float tied[4][3] = {{1.0f, -1.0f, 0.0f}, {1.0f, 1.0f, 0.0f}, {1.0f, -1.0f, 0.0f}, {1.0f, 1.0f, 0.0f}};
    static const float zero[4][3] = {{0.0f, 0.0f, 0.0f}, {0.0f, 0.0f, 0.0f}, {0.0f, 0.0f, 0.0f}, {0.0f, 0.0f, 0.0f}};
    static const float wide[4][3] = {{1.0f, -0.9f, -0.9f}, {1.0f, 6.0f, -0.9f}, {1.0f, -0.9f, 0.9f}, {1.0f, 6.0f, 0.9f}};
    static const DWORD unsettled[] = {12};
    DWORD face, filter, number = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("SakeCube");
    line("aim", aim(21, NULL));
    render(7, 0);
    render(22, 1);
    render(137, 0);
    stage(0, 1, 2);
    stage(0, 2, 2);
    line("create", SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, 8, 1, 0, 21, 1, (DWORD)&plain));
    line("create", SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, 16, 0, 0, 21, 1, (DWORD)&layered));
    fill(plain, 8, 1, 0);
    fill(layered, 16, 5, 1);
    call1(DEVICE8_SET_VERTEX_SHADER, DIRECTED);
    for (filter = 1; filter <= 2; filter++) {
        stage(0, 16, filter);
        stage(0, 17, filter);
        call2(DEVICE8_SET_TEXTURE, 0, (DWORD)plain);
        for (face = 0; face < 6; face++) {
            facing(number++, face, 1.0f);
        }
        facing(number++, 4, 0.8125f);
        shown(number++, across[0], level);
        shown(number++, across[1], level);
        shown(number++, across[2], level);
        shown(number++, tied, level);
        shown(number++, zero, level);
        if (is_settled(unsettled, COUNT(unsettled), number)) {
            shown(number, across[0], deep);
        }
        number++;
    }
    /* 小さい段: 点と線形の段の選び。 */
    stage(0, 16, 1);
    stage(0, 17, 1);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)layered);
    stage(0, 18, 1);
    shown(number++, wide, level);
    facing(number++, 1, 1.0f);
    shown(number++, across[2], level);
    /* 29 から 31 は使わない番号。 */
    number += 3;
    /* 座標の外の扱いの違い。 */
    stage(0, 18, 0);
    stage(0, 16, 2);
    stage(0, 17, 2);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)plain);
    for (filter = 1; filter <= 4; filter += 3) {
        stage(0, 13, filter);
        stage(0, 14, filter);
        stage(0, 25, filter);
        facing(number++, 0, 1.0f);
        shown(number++, across[0], level);
    }
    reflected(36);
    ExitProcess(42);
}
