/* 横の縮小率 2.5 の前後で、段ごとに色が一様な三角形の (0,3) を測る。 */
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
static DWORD sample(float scale, DWORD filter, DWORD first_level) {
    static DWORD tri[] = {
        0, 0, 0, ONE, 0xffffffff, 0, 0,
        0x41c00000, 0, 0, ONE, 0xffffffff, 0, 0,
        0, 0x41c00000, 0, ONE, 0xffffffff, 0, 0x40400000
    };
    DWORD locked[2], color;
    tri[12] = bits(3.0f * scale);
    state(18, filter);
    state(20, first_level);
    check(clear(1, 0, ONE, 0));
    check(call0(DEVICE8_BEGIN_SCENE));
    check(draw_up(4, 1, tri, 7));
    check(call0(DEVICE8_END_SCENE));
    check(SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10));
    color = *(const DWORD *)(locked[1] + 3 * locked[0]);
    check(SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target));
    return color;
}

void entry(void) {
    /* 最初は緑の 171 と 40 で丸めの境を見る。次は青の 0 と 255 で段間の重みを読む。 */
    static const DWORD colors[][3] = {{0, 0xdc13ab0c, 0x7e44280c}, {0, 0x3506e300, 0x903963ff}};
    void *texture;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d8mipstep\r\n");
    start("d3d8mipstep");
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
    state(16, 3);
    state(17, 1);
    state(21, 3);
    for (i = 0; i < COUNT(colors); i++) {
        DWORD levels[2], mixed[4];
        fill_levels(texture, colors[i]);
        levels[0] = sample(2.5f, 1, 0);
        levels[1] = sample(2.5f, 1, 2);
        mixed[0] = sample(2.5f - 1.0f / 1024, 2, 0);
        mixed[1] = sample(2.5f, 2, 0);
        mixed[2] = sample(2.5f + 1.0f / 1024, 2, 0);
        mixed[3] = sample(2.5f + 1.0f / 64, 2, 0);
        d3d_words("levels", i, levels, COUNT(levels));
        d3d_words("mixed", i, mixed, COUNT(mixed));
    }
    ExitProcess(42);
}
