/* 段間の補間結果が整数の中点とその両側になる色を、増減の両向きで測る。 */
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

/* 第 1・2 段と第 0・1 段に同じ色対を置くため MAGFILTER に合わせて交互の色を反転する。 */
static DWORD pair(void *texture, float scale, DWORD mag, DWORD a, DWORD b) {
    DWORD levels[3];
    levels[0] = mag == 1 ? b : a;
    levels[1] = mag == 1 ? a : b;
    levels[2] = levels[0];
    fill_levels(texture, levels);
    return sample(scale);
}

/* 各成分の基準値は A=126, R=127, G=128, B=129。a と b はそこからの差。 */
static DWORD shade(int offset) {
    return 0x7e7f8081u + (DWORD)offset * 0x01010101u;
}

static void sweep(void *texture, DWORD mag, DWORD m, float scale, int a, int b, int da, int db) {
    DWORD values[7];
    state(16, mag);
    values[0] = pair(texture, scale, mag, 0, 0xffffffff);
    for (int i = -1; i <= 1; i++) {
        values[i + 2] = pair(texture, scale, mag, shade(a + i * da), shade(b + i * db));
        values[i + 5] = pair(texture, scale, mag, shade(1 - a + i * da), shade(1 - b + i * db));
    }
    d3d_words(mag == 1 ? "point" : "aniso", m, values, COUNT(values));
}

void entry(void) {
    void *texture;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d8miphalf\r\n");
    start("d3d8miphalf");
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
    state(17, 1);
    state(18, 2);
    state(21, 3);
    for (DWORD mag = 1; mag <= 3; mag += 2) {
        /* m/32 の補間で中点から ±2/32、±1/32、±16/32 だけ離れる。 */
        sweep(texture, mag, 10, 2.5f, -2, 6, 1, -2);
        sweep(texture, mag, 11, 2.515625f, -5, 11, -1, 2);
        sweep(texture, mag, 16, 2.8284271f, 0, 1, 1, 0);
    }
    ExitProcess(42);
}
