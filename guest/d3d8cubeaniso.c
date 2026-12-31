/* 立方体と体積のテクスチャの異方性の取り方を、線形と並べて測る Direct3D 8 のゲスト。 */
#include "d3d8dev.h"

/* D3DFVF_XYZRHW | D3DFVF_TEX1 | D3DFVF_TEXCOORDSIZE3(0)。 */
#define DIRECTED 0x10104u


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

static DWORD scene_number;

static void *cube_of(DWORD edge, DWORD levels) {
    void *made = 0;
    line("cube", SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, edge, levels, 0, 21, 1, (DWORD)&made));
    fill(made, edge, levels, 0);
    return made;
}

static void *volume_of(DWORD side, DWORD levels) {
    void *made = 0;
    DWORD locked[3];
    DWORD level, x, y, z;
    line("volume", SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, side, side, side, levels, 0, 21, 1, (DWORD)&made));
    for (level = 0; level < levels; level++) {
        DWORD w = side >> level ? side >> level : 1;
        SLOT(CALL4, made, VOLUMETEXTURE8_LOCK_BOX)(made, level, (DWORD)locked, 0, 0);
        for (z = 0; z < w; z++) {
            for (y = 0; y < w; y++) {
                DWORD *row = (DWORD *)(locked[2] + z * locked[1] + y * locked[0]);
                for (x = 0; x < w; x++) {
                    row[x] = word();
                }
            }
        }
        SLOT(CALL1, made, VOLUMETEXTURE8_UNLOCK_BOX)(made, level);
    }
    return made;
}

/* 斜めに倒した四角と、正面の四角と、足跡の大きい四角。 */
static void set(void) {
    static const float level[4] = {1.0f, 1.0f, 1.0f, 1.0f};
    static const float deep[4] = {1.0f, 1.0f, 0.125f, 0.125f};
    static const float side[4] = {1.0f, 0.2f, 1.0f, 0.2f};
    static const float near_face[4][3] = {{1.0f, 0.93f, 0.81f}, {1.0f, 0.91f, -0.77f}, {1.0f, -0.87f, 0.79f}, {1.0f, -0.83f, -0.85f}};
    static const float across[4][3] = {{-0.9f, 0.7f, 1.0f}, {1.3f, 0.6f, 0.4f}, {-0.8f, -0.7f, 0.9f}, {1.1f, -0.75f, 0.3f}};
    static const float small[4][3] = {{0.1f, 0.2f, 1.0f}, {0.35f, 0.21f, 1.0f}, {0.12f, -0.1f, 1.0f}, {0.33f, -0.07f, 1.0f}};
    shown(scene_number++, near_face, level);
    shown(scene_number++, near_face, deep);
    shown(scene_number++, near_face, side);
    /* 正面の傾いた向きは、面の境目にちょうど乗る画素があるので描かない (docs/measured/d3d8.md)。 */
    scene_number++;
    shown(scene_number++, across, deep);
    shown(scene_number++, small, level);
}

void entry(void) {
    static const DWORD ways[][4] = {
        {2, 2, 0, 1}, {3, 3, 0, 1}, {3, 3, 0, 2}, {3, 3, 0, 16}, {3, 2, 0, 16}, {2, 3, 0, 16}, {1, 1, 0, 1}, {1, 3, 0, 16}, {3, 1, 0, 16},
        {2, 2, 1, 1}, {3, 3, 1, 1}, {3, 3, 1, 4}, {2, 3, 1, 4}, {2, 2, 2, 1}, {3, 3, 2, 1}, {3, 3, 2, 4},
    };
    void *textures[4];
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8cubeaniso");
    line("aim", aim(21, NULL));
    render(7, 0);
    render(22, 1);
    render(137, 0);
    stage(0, 1, 2);
    stage(0, 2, 2);
    stage(0, 13, 3);
    stage(0, 14, 3);
    stage(0, 25, 3);
    textures[0] = cube_of(8, 1);
    textures[1] = cube_of(16, 5);
    textures[2] = volume_of(8, 1);
    textures[3] = volume_of(16, 5);
    for (i = 0; i < COUNT(textures); i++) {
        call2(DEVICE8_SET_TEXTURE, 0, (DWORD)textures[i]);
        for (k = 0; k < COUNT(ways); k++) {
            /* 立方体の小さい段の線形の混ぜは、実機と違う画素が残る (docs/measured/d3d8.md)。 */
            if (i < 2 && ways[k][2] == 2) {
                scene_number += 6;
                continue;
            }
            stage(0, 16, ways[k][0]);
            stage(0, 17, ways[k][1]);
            stage(0, 18, ways[k][2]);
            stage(0, 21, ways[k][3]);
            call1(DEVICE8_SET_VERTEX_SHADER, DIRECTED);
            set();
        }
    }
    put("d3d8cubeaniso: end\r\n");
    ExitProcess(42);
}
