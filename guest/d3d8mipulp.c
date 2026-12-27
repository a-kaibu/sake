/* 第1段と第2段の境を、隣り合う4つの単精度のテクスチャ座標で読む。 */
#include "d3d8dev.h"

static void check(DWORD hr) {
    if (hr != 0) {
        line("failed", hr);
        ExitProcess(4);
    }
}

static void state(DWORD key, DWORD value) {
    check(call3(DEVICE8_SET_TEXTURE_STAGE_STATE, 0, key, value));
}

static void levels(void) {
    static const DWORD colors[] = {0xffff0000, 0xff00ff00, 0xff0000ff};
    void *texture;
    DWORD i;
    check(SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 3, 0, 21, 1, (DWORD)&texture));
    for (i = 0; i < COUNT(colors); i++) {
        DWORD rect[2], y;
        check(SLOT(CALL4, texture, TEXTURE8_LOCK_RECT)(texture, i, (DWORD)rect, 0, 0));
        for (y = 0; y < (8u >> i); y++) {
            d3d_fill((DWORD *)(rect[1] + y * rect[0]), 8u >> i, colors[i]);
        }
        check(SLOT(CALL1, texture, TEXTURE8_UNLOCK_RECT)(texture, i));
    }
    check(call2(DEVICE8_SET_TEXTURE, 0, (DWORD)texture));
}

/* 一辺16。右の u と下の v に同じビット列を置き、(0,3) を読む。 */
static DWORD sample(DWORD uv) {
    static DWORD tri[] = {
        0, 0, 0, ONE, 0xffffffff, 0, 0,
        0x41800000, 0, 0, ONE, 0xffffffff, 0, 0x80000000,
        0, 0x41800000, 0, ONE, 0xffffffff, 0, 0
    };
    DWORD rect[2], pixel;
    tri[12] = uv;
    tri[20] = uv;
    check(clear(1, 0, ONE, 0));
    check(call0(DEVICE8_BEGIN_SCENE));
    check(draw_up(4, 1, tri, 7));
    check(call0(DEVICE8_END_SCENE));
    check(SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)rect, 0, 0x10));
    pixel = *(const DWORD *)(rect[1] + 3 * rect[0]);
    check(SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target));
    return pixel;
}

static void row(const char *name, DWORD filter, DWORD cap) {
    DWORD i, colors[4];
    state(16, filter);
    state(17, filter);
    state(21, cap);
    for (i = 0; i < COUNT(colors); i++) {
        colors[i] = sample(0x40b4ffffu + i);
    }
    d3d_words(name, cap, colors, COUNT(colors));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d8mipulp\r\n");
    start("d3d8mipulp");
    check(aim(21, NULL));
    levels();
    check(call2(DEVICE8_SET_RENDER_STATE, 22, 1));
    check(call2(DEVICE8_SET_RENDER_STATE, 7, 0));
    check(call1(DEVICE8_SET_VERTEX_SHADER, 0x144));
    state(1, 2);
    state(2, 2);
    state(4, 2);
    state(5, 2);
    state(13, 1);
    state(14, 2);
    state(18, 1);
    row("point", 1, 1);
    row("aniso", 3, 1);
    row("aniso", 3, 2);
    row("aniso", 3, 4);
    ExitProcess(42);
}
