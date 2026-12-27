/* 立方体の点の標本の座標を、一辺 256 の面で読み出す調べ物のゲスト。 */
#define SCENE_DUMP
#include "d3d8dev.h"

#define DIRECTED 0x10104u
#define EDGE 256u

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

void entry(void) {
    static const float rhws[4][4] = {{1.0f, 1.0f, 1.0f, 1.0f}, {1.0f, 0.25f, 0.5f, 2.0f}, {0.5f, 0.5f, 0.125f, 0.125f}, {4.0f, 1.0f, 4.0f, 1.0f}};
    static const float quads[2][4][3] = {
        {{-2.0f, -0.5f, 1.0f}, {2.0f, -0.5f, 1.0f}, {-2.0f, 0.5f, 1.0f}, {2.0f, 0.5f, 1.0f}},
        {{1.0f, -1.0f, -1.0f}, {1.0f, 1.0f, -1.0f}, {1.0f, -1.0f, 1.0f}, {1.0f, 1.0f, 1.0f}},
    };
    void *cube = NULL;
    DWORD locked[2];
    DWORD face, x, y, q, r;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("SakeCubeP");
    line("aim", aim(21, NULL));
    render(7, 0);
    render(22, 1);
    render(137, 0);
    stage(0, 1, 2);
    stage(0, 2, 2);
    line("create", SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, EDGE, 1, 0, 21, 1, (DWORD)&cube));
    for (face = 0; face < 6; face++) {
        SLOT(CALL5, cube, CUBETEXTURE8_LOCK_RECT)(cube, face, 0, (DWORD)locked, 0, 0);
        for (y = 0; y < EDGE; y++) {
            DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
            for (x = 0; x < EDGE; x++) {
                row[x] = 0xFF000000u | (face << 16) | (x << 8) | y;
            }
        }
        SLOT(CALL2, cube, CUBETEXTURE8_UNLOCK_RECT)(cube, face, 0);
    }
    call1(DEVICE8_SET_VERTEX_SHADER, DIRECTED);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)cube);
    stage(0, 16, 1);
    stage(0, 17, 1);
    for (q = 0; q < 2; q++) {
        for (r = 0; r < 4; r++) {
            shown(q * 4 + r, quads[q], rhws[r]);
        }
    }
    ExitProcess(42);
}
