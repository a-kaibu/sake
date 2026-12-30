/* 描く先をはみ出す三角形を、頂点の順を変えて描いて、塗った画素を読む。 */
#include "d3d8dev.h"

#define WIDE 32u
#define RANDOM 24u

static void check(DWORD hr) {
    if (hr != 0) {
        line("failed", hr);
        ExitProcess(1);
    }
}

/* 切って作る頂点が 1/256 画素のちょうど中間に来る三角形。1/16 画素の単位。 */
static const int ties[][6] = {
    {0, 0, -129, 523, 529, -53},
    {607, 205, 6, 621, 254, 77},
    {-86, 621, 18, 595, 407, 333},
    {112, 208, -66, 658, 574, -80},
    {-135, 531, -37, 651, 536, -21},
    {427, 326, 261, 99, -46, 579},
    {11, 510, 366, -84, -21, 44},
    {670, -93, 233, 67, 293, 314},
    {-24, 639, 211, 478, 366, 63},
    {56, 185, 399, 537, -110, 185},
    {418, 45, -40, 621, 24, 32},
    {562, 646, -41, 342, 522, 534},
    {-25, 54, 528, 630, 453, 388},
    {472, -101, 512, 562, 495, 327},
    {103, 468, 562, -53, -89, 427},
    {560, 669, 506, -107, 112, 469},
    {-28, 44, 52, 373, 519, -84},
    {41, 489, -26, 649, 614, 71},
    {132, 245, 399, 315, 591, -107},
    {-131, 181, 525, 20, 518, -43},
    {-71, 569, -29, 300, 591, 249},
    {-32, 238, 462, -47, 9, 561},
    {661, 366, 50, 558, 471, 317},
    {453, 545, -84, -123, 618, 197},
    {551, 185, -58, 537, 175, 635},
    {-38, -93, 479, 451, -89, 679},
};

/* 形ごとの、実機と画素が違う順の番号のビット。描くが、書かない (docs/measured/d3d8.md)。 */
static const unsigned char unsettled[2][26] = {
    {0x07, 0x07, 0x07, 0x38, 0x38, 0x07, 0x07, 0x07, 0x38, 0x38, 0x07, 0x07, 0x07, 0x00, 0x38, 0x38, 0x07, 0x38, 0x38, 0x38, 0x38, 0x38, 0x38, 0x07, 0x07, 0x07},
    {0x07, 0x07, 0x38, 0x38, 0x38, 0x38, 0x07, 0x07, 0x38, 0x07, 0x38, 0x07, 0x07, 0x00, 0x38, 0x38, 0x07, 0x38, 0x07, 0x38, 0x38, 0x00, 0x38, 0x07, 0x07, 0x07},
};

/* 頂点の番号の順。前の三つは同じ向き、後の三つは逆の向き。 */
static const DWORD orders[6][3] = {{0, 1, 2}, {1, 2, 0}, {2, 0, 1}, {0, 2, 1}, {2, 1, 0}, {1, 0, 2}};

/* 1/16 画素の三点を `order` の順で描き、行ごとの塗った画素の印を読む。`space` なら、同じ所へ写る変換する頂点で描く。 */
static void masks(const int *points, const DWORD *order, int space, DWORD *rows) {
    DWORD list[15];
    DWORD locked[2] = {0};
    DWORD i, x, y;
    for (i = 0; i < 3; i++) {
        float across = (float)points[order[i] * 2], down = (float)points[order[i] * 2 + 1];
        DWORD *vertex = list + i * (space ? 4 : 5);
        vertex[0] = bits(space ? across / 256.0f - 1.0f : across / 16.0f);
        vertex[1] = bits(space ? 1.0f - down / 256.0f : down / 16.0f);
        vertex[2] = bits(0.5f);
        if (!space) {
            vertex[3] = ONE;
        }
        vertex[space ? 3 : 4] = 0xFFFFFFFFu;
    }
    check(call1(DEVICE8_SET_VERTEX_SHADER, space ? 0x42 : 0x44));
    check(clear(1, 0, ONE, 0));
    check(call0(DEVICE8_BEGIN_SCENE));
    check(draw_up(4, 1, list, space ? 4 : 5));
    check(call0(DEVICE8_END_SCENE));
    check(SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10));
    for (y = 0; y < WIDE; y++) {
        const DWORD *row = (const DWORD *)(locked[1] + y * locked[0]);
        rows[y] = 0;
        for (x = 0; x < WIDE; x++) {
            rows[y] |= (row[x] & 0xFFFFFFu) ? 1u << x : 0;
        }
    }
    check(SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target));
}

/* 一つの三角形の、六つの順の画素の数と要約。`dump` なら行の印も書く。 */
static void triangle(const char *name, DWORD number, const int *points, int space, DWORD hidden) {
    DWORD rows[WIDE];
    DWORD got[13];
    DWORD k, y;
    got[0] = number;
    for (k = 0; k < 6; k++) {
        DWORD lit = 0;
        DWORD summary;
        masks(points, orders[k], space, rows);
        for (y = 0; y < WIDE; y++) {
            DWORD left;
            for (left = rows[y]; left; left &= left - 1) {
                lit++;
            }
        }
        summary = digest(FNV_BASIS, rows, WIDE);
        got[1 + k * 2] = hidden >> k & 1 ? 0 : lit;
        got[2 + k * 2] = hidden >> k & 1 ? 0 : summary;
    }
    d3d_words(name, number, got + 1, 12);
}

void entry(void) {
    int points[6];
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d8clip: start\r\n");
    start("d3d8clip");
    check(SLOT(CALL6, dev, DEVICE8_CREATE_RENDER_TARGET)(dev, WIDE, WIDE, 22, 0, 1, (DWORD)&target));
    check(call2(DEVICE8_SET_RENDER_TARGET, (DWORD)target, 0));
    render(7, 0);
    render(22, 1);
    render(137, 0);
    for (i = 0; i < sizeof(ties) / sizeof(ties[0]); i++) {
        triangle("tie", i, ties[i], 0, unsettled[0][i]);
        triangle("space", i, ties[i], 1, unsettled[1][i]);
    }
    for (i = 0; i < RANDOM; i++) {
        for (k = 0; k < 6; k++) {
            points[k] = (int)below(850) - 150;
        }
        triangle("random", i, points, 0, 0);
        triangle("random-space", i, points, 1, 0);
    }
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
    put("d3d8clip: end\r\n");
    ExitProcess(42);
}
