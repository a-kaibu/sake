/* Direct3D 8 の (12,6) で、頂点色の補間と定数の 8 ビット化を分けて測る。 */
#include "d3d8dev.h"

static void check(DWORD hr) {
    if (hr != 0) {
        line("failed", hr);
        ExitProcess(1);
    }
}

/* 画面の (0,0), (24,0), (0,24)。赤は 126 から 127、緑は 127 から 128。 */
static DWORD pixel(void) {
    static const DWORD tri[] = {
        0xbf800000, ONE, 0, 0x007e7f00,
        ONE, ONE, 0, 0xff7f80ff,
        0xbf800000, 0xbf800000, 0, 0x007e7f00
    };
    DWORD locked[2] = {0};
    DWORD result;
    check(clear(1, 0, ONE, 0));
    check(call0(DEVICE8_BEGIN_SCENE));
    check(draw_up(4, 1, tri, 4));
    check(call0(DEVICE8_END_SCENE));
    check(SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10));
    result = ((const DWORD *)(locked[1] + 6 * locked[0]))[12];
    check(SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target));
    return result;
}

static DWORD use(const DWORD *code) {
    DWORD id = 0;
    check(call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)code, (DWORD)&id));
    check(call1(DEVICE8_SET_PIXEL_SHADER, id));
    return id;
}

static void drop(DWORD id) {
    check(call1(DEVICE8_SET_PIXEL_SHADER, 0));
    check(call1(DEVICE8_DELETE_PIXEL_SHADER, id));
}

static DWORD paint(const DWORD *rgba) {
    check(call3(DEVICE8_SET_PIXEL_SHADER_CONSTANT, 0, (DWORD)rgba, 1));
    return pixel();
}

/* 正の単精度のビット列を二分する。定数を描くときは赤 127、他 128 に上がる境。
 * cmp では引き算の結果が負に変わる境。両側での定数は RGBA 順、画素は ARGB。 */
static void boundary(const char *label, BOOL pack) {
    static const DWORD shift[] = {16, 8, 0, 24};
    DWORD lo[4], hi[4], mid[4], value, i;
    for (i = 0; i < 4; i++) {
        lo[i] = 0x3ee80000;
        hi[i] = 0x3f080000;
    }
    /* 4 成分とも初めの幅は 2 の 21 乗で、同時に幅 1 まで狭まる。 */
    while (hi[0] - lo[0] > 1) {
        for (i = 0; i < 4; i++) {
            mid[i] = (lo[i] + hi[i]) / 2;
        }
        value = paint(mid);
        for (i = 0; i < 4; i++) {
            DWORD byte = (value >> shift[i]) & 255u;
            if (pack ? byte >= (i == 0 ? 127u : 128u) : byte == 0) {
                hi[i] = mid[i];
            } else {
                lo[i] = mid[i];
            }
        }
    }
    d3d_words(label, paint(lo), lo, 4);
    d3d_words(label, paint(hi), hi, 4);
}

static void set_stage(DWORD which, DWORD value) {
    check(call3(DEVICE8_SET_TEXTURE_STAGE_STATE, 0, which, value));
}

void entry(void) {
    /* ps_1_4。mov r0, v0 と mov r0, c0。 */
    static const DWORD vertex[] = {0xffff0104, 1, 0x800f0000, 0x90e40000, 0xffff};
    static const DWORD direct[] = {0xffff0104, 1, 0x800f0000, 0xa0e40000, 0xffff};
    /* sub r0, c3, c0 / cmp r0, r0, c1, c2。次に c3 を v0 に替えて補間値を測る。 */
    DWORD compare[] = {
        0xffff0104, 3, 0x800f0000, 0xa0e40003, 0xa0e40000,
        88, 0x800f0000, 0x80e40000, 0xa0e40001, 0xa0e40002, 0xffff
    };
    static const DWORD constants[] = {
        ONE, ONE, ONE, ONE, 0, 0, 0, 0,
        0x3efdfdfe, 0x3f000000, 0x3f000000, 0x3f000000
    };
    DWORD id;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d8round: start\r\n");
    start("d3d8round");
    check(aim(21, NULL));
    check(call2(DEVICE8_SET_RENDER_STATE, 7, 0));
    check(call2(DEVICE8_SET_RENDER_STATE, 22, 1));
    check(call2(DEVICE8_SET_RENDER_STATE, 137, 0));
    set_stage(1, 2);
    set_stage(2, 0);
    set_stage(4, 2);
    set_stage(5, 0);
    check(call1(DEVICE8_SET_VERTEX_SHADER, 0x42));
    line("fixed", pixel());
    id = use(vertex);
    line("vertex", pixel());
    drop(id);
    id = use(direct);
    line("mid", paint(constants + 8));
    boundary("pack", TRUE);
    drop(id);
    id = use(compare);
    check(call3(DEVICE8_SET_PIXEL_SHADER_CONSTANT, 1, (DWORD)constants, 3));
    boundary("control", FALSE);
    drop(id);
    compare[3] = 0x90e40000;
    id = use(compare);
    check(call3(DEVICE8_SET_PIXEL_SHADER_CONSTANT, 1, (DWORD)constants, 3));
    boundary("interpolate", FALSE);
    drop(id);
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
    ExitProcess(42);
}
