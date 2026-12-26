/* Direct3D 8 の画面の座標を渡す頂点の、色の補間の値を画素ごとにビット単位で読む。 */
#include "d3d8dev.h"

static void check(DWORD hr) {
    if (hr != 0) {
        line("failed", hr);
        ExitProcess(1);
    }
}

/* 頂点の色の並び (左上、右上、左下)。成分は ARGB の語。 */
/* 頂点の色 (左上、右上、左下)。どの成分も 0 でない。 */
static const DWORD colors[][3] = {
    {0x017E7F01, 0xFF7F80FF, 0x017E7F01}, {0x01010305, 0x80024607, 0xC0FF0133}
};
/* 面の一辺。16 と 32 は傾きの逆数が割り切れる。 */
static const DWORD sides[] = {16, 32, 24};
/* 読む画素の横と縦。 */
static const DWORD places[][2] = {{0, 0}, {1, 0}, {5, 0}, {8, 0}, {12, 0}, {0, 7}, {5, 3}, {12, 3}};
static DWORD side;

static DWORD triangle[18];
static DWORD stride;

static DWORD pixel(DWORD x, DWORD y) {
    DWORD locked[2] = {0};
    DWORD result;
    check(clear(1, 0, ONE, 0));
    check(call0(DEVICE8_BEGIN_SCENE));
    check(draw_up(4, 1, triangle, stride));
    check(call0(DEVICE8_END_SCENE));
    check(SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10));
    result = ((const DWORD *)(locked[1] + y * locked[0]))[x];
    check(SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target));
    return result;
}
static DWORD use(const DWORD *code) {
    DWORD id = 0;
    check(call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)code, (DWORD)&id));
    check(call1(DEVICE8_SET_PIXEL_SHADER, id));
    return id;
}

/* 頂点の色の補間の値の単精度のビット列 (RGBA 順) を二分して読む。v0 - c0 が負でない間は白。 */
static void measured(DWORD set, DWORD x, DWORD y) {
    static const DWORD shift[] = {16, 8, 0, 24};
    DWORD lo[4] = {0}, hi[4], mid[4], value, i, step;
    for (i = 0; i < 4; i++) {
        hi[i] = 0x3f800001;
    }
    for (step = 0; step < 30; step++) {
        for (i = 0; i < 4; i++) {
            mid[i] = (lo[i] + hi[i]) / 2;
        }
        check(call3(DEVICE8_SET_PIXEL_SHADER_CONSTANT, 0, (DWORD)mid, 1));
        value = pixel(x, y);
        for (i = 0; i < 4; i++) {
            if (((value >> shift[i]) & 255u) == 0) {
                hi[i] = mid[i];
            } else {
                lo[i] = mid[i];
            }
        }
    }
    d3d_words("v", (set << 16) | (y << 8) | x, lo, 4);
}

static void corner(DWORD k, DWORD x, DWORD y, DWORD color) {
    DWORD *to = triangle + k * 5;
    to[0] = bits((float)x);
    to[1] = bits((float)y);
    to[2] = 0;
    to[3] = ONE;
    to[4] = color;
}

static void set_stage(DWORD which, DWORD value) {
    check(call3(DEVICE8_SET_TEXTURE_STAGE_STATE, 0, which, value));
}

void entry(void) {
    static const DWORD compare[] = {
        0xffff0104, 3, 0x800f0000, 0x90e40000, 0xa0e40000,
        88, 0x800f0000, 0x80e40000, 0xa0e40001, 0xa0e40002, 0xffff
    };
    static const DWORD constants[] = {ONE, ONE, ONE, ONE, 0, 0, 0, 0};
    DWORD set, place, size;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d8vshade: start\r\n");
    start("d3d8vshade");
    check(call2(DEVICE8_SET_RENDER_STATE, 7, 0));
    check(call2(DEVICE8_SET_RENDER_STATE, 22, 1));
    check(call2(DEVICE8_SET_RENDER_STATE, 137, 0));
    set_stage(1, 2);
    set_stage(2, 0);
    set_stage(4, 2);
    set_stage(5, 0);
    check(call1(DEVICE8_SET_VERTEX_SHADER, 0x44));
    stride = 5;
    use(compare);
    check(call3(DEVICE8_SET_PIXEL_SHADER_CONSTANT, 1, (DWORD)constants, 2));
    for (size = 0; size < COUNT(sides); size++) {
        side = sides[size];
        check(SLOT(CALL6, dev, DEVICE8_CREATE_RENDER_TARGET)(dev, side, side, 21, 0, 1, (DWORD)&target));
        check(call2(DEVICE8_SET_RENDER_TARGET, (DWORD)target, 0));
        line("side", side);
        for (set = 0; set < COUNT(colors); set++) {
            corner(0, 0, 0, colors[set][0]);
            corner(1, side, 0, colors[set][1]);
            corner(2, 0, side, colors[set][2]);
            for (place = 0; place < COUNT(places); place++) {
                measured(set, places[place][0], places[place][1]);
            }
        }
    }
    put("d3d8vshade: end\r\n");
    ExitProcess(42);
}
