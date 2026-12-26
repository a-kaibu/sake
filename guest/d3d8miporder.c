/* 2 色を混ぜるときに差、積、和をどこで単精度に丸めるかを見分ける。 */
#include "d3d8dev.h"

static void check(DWORD hr) {
    if (hr != 0) {
        line("failed", hr);
        ExitProcess(1);
    }
}

static void state(DWORD key, DWORD value) {
    check(call3(DEVICE8_SET_TEXTURE_STAGE_STATE, 0, key, value));
}

static void fill_levels(void *texture, const DWORD *colors) {
    DWORD level;
    check(call2(DEVICE8_SET_TEXTURE, 0, 0));
    for (level = 0; level < 3; level++) {
        DWORD locked[2], y;
        DWORD size = 8u >> level;
        check(SLOT(CALL4, texture, TEXTURE8_LOCK_RECT)(texture, level, (DWORD)locked, 0, 0));
        for (y = 0; y < size; y++) {
            d3d_fill((DWORD *)(locked[1] + y * locked[0]), size, colors[level]);
        }
        check(SLOT(CALL1, texture, TEXTURE8_UNLOCK_RECT)(texture, level));
    }
    check(call2(DEVICE8_SET_TEXTURE, 0, (DWORD)texture));
}

/* 三角形の横幅 24、テクスチャの幅 8。第 2 頂点の u は横の縮小率の 3 倍。 */
static DWORD sample(float scale) {
    static DWORD tri[] = {
        0, 0, 0, ONE, 0xffffffff, 0, 0,
        0x41c00000, 0, 0, ONE, 0xffffffff, 0, 0,
        0, 0x41c00000, 0, ONE, 0xffffffff, 0, 0x40400000
    };
    DWORD locked[2], color;
    tri[12] = bits(3.0f * scale);
    check(clear(1, 0, ONE, 0));
    check(call0(DEVICE8_BEGIN_SCENE));
    check(draw_up(4, 1, tri, 7));
    check(call0(DEVICE8_END_SCENE));
    check(SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10));
    color = *(const DWORD *)(locked[1] + 3 * locked[0]);
    check(SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target));
    return color;
}

/* 第 1 段と第 2 段を一色に固定する。第 0 段は透明な黒。 */
static DWORD blend(void *texture, float scale, DWORD a, DWORD b) {
    DWORD levels[3] = {0, a, b};
    fill_levels(texture, levels);
    return sample(scale);
}

/* 先頭は黒と白。続く 2 組は各成分が整数の中点になるように選び、逆向きでも測る。 */
static void compare(void *texture, DWORD m, float scale, DWORD a, DWORD b, DWORD c, DWORD d) {
    DWORD values[5];
    values[0] = blend(texture, scale, 0, 0xffffffff);
    values[1] = blend(texture, scale, a, b);
    values[2] = blend(texture, scale, b, a);
    values[3] = blend(texture, scale, c, d);
    values[4] = blend(texture, scale, d, c);
    d3d_words("order", m, values, COUNT(values));
}

void entry(void) {
    void *texture;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d8miporder\r\n");
    start("d3d8miporder");
    check(aim(21, NULL));
    check(SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 3, 0, 21, 1, (DWORD)&texture));
    check(call2(DEVICE8_SET_RENDER_STATE, 22, 1));
    check(call2(DEVICE8_SET_RENDER_STATE, 7, 0));
    check(call1(DEVICE8_SET_VERTEX_SHADER, 0x144));
    state(1, 2);
    state(2, 2);
    state(4, 2);
    state(5, 2);
    state(13, 1);
    state(14, 2);
    state(16, 1);
    state(17, 1);
    state(18, 2);
    state(21, 3);
    compare(texture, 10, 2.5f, 0x00010615, 0x08594e3d, 0xfffeec55, 0x77e6740d);
    compare(texture, 11, 2.515625f, 0x00010107, 0xb0113197, 0xfffeef0d, 0x4fee7f9d);
    compare(texture, 16, 2.8284271f, 0x01040404, 0x04010f1f, 0x7e7f8081, 0x7f808182);
    ExitProcess(42);
}
