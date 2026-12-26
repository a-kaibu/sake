/* 同じ三画素で、切り取り・色の中点・段の境・異方性の標本を別々に測る。 */
#include "d3d8dev.h"

static void check(DWORD hr) {
    if (hr != 0) {
        line("failed", hr);
        ExitProcess(1);
    }
}

static void sample(const char *name, const DWORD *vertices, DWORD stride, DWORD x) {
    DWORD locked[2] = {0};
    const DWORD *row;
    check(clear(1, 0, ONE, 0));
    check(call0(DEVICE8_BEGIN_SCENE));
    check(draw_up(4, 1, vertices, stride));
    check(call0(DEVICE8_END_SCENE));
    check(SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10));
    row = (const DWORD *)(locked[1] + 6 * locked[0]);
    d3d_words(name, x, row + x - 1, 3);
    check(SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target));
}

static void colors(void) {
    /* 画面の (0,0), (24,0), (0,24)。赤は 126→127、緑は 127→128。 */
    static const DWORD tri[] = {
        0xBF800000, ONE, 0, 0x007E7F00,
        ONE, ONE, 0, 0xFF7F80FF,
        0xBF800000, 0xBF800000, 0, 0x007E7F00
    };
    DWORD plane[4] = {ONE, 0, 0, 0};
    check(call1(DEVICE8_SET_VERTEX_SHADER, 0x42));
    sample("round", tri, 4, 12);
    check(call2(DEVICE8_SET_CLIP_PLANE, 0, (DWORD)plane));
    check(call2(DEVICE8_SET_RENDER_STATE, 152, 1));
    sample("clip.left", tri, 4, 12);
    plane[0] = bits(-1.0f);
    check(call2(DEVICE8_SET_CLIP_PLANE, 0, (DWORD)plane));
    sample("clip.right", tri, 4, 12);
    check(call2(DEVICE8_SET_RENDER_STATE, 152, 0));
}

static void set(DWORD state, DWORD value) {
    check(call3(DEVICE8_SET_TEXTURE_STAGE_STATE, 0, state, value));
}

static void filters(void) {
    static const float bias[] = {0.09375f, 0.125f, 0.5f, 0.875f, 0.90625f};
    /* 横は 1 画素に 4 テクセル、縦は 1。段の番号は赤、縦縞はアルファ。 */
    DWORD tri[] = {
        0, 0, 0, ONE, bits(0.03125f), 0,
        bits(24), 0, 0, ONE, bits(6.03125f), 0,
        0, bits(24), 0, ONE, bits(0.03125f), bits(1.5f)
    };
    void *texture = NULL;
    DWORD k;
    check(SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 16, 16, 5, 0, 21, 1, (DWORD)&texture));
    for (k = 0; k < 5; k++) {
        DWORD locked[2] = {0};
        DWORD y, x;
        check(SLOT(CALL4, texture, TEXTURE8_LOCK_RECT)(texture, k, (DWORD)locked, 0, 0));
        for (y = 0; y < (16u >> k); y++) {
            DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
            for (x = 0; x < (16u >> k); x++) {
                row[x] = (k * 48u << 16) | ((x & 1) ? 0 : 0xFF000000u);
            }
        }
        check(SLOT(CALL1, texture, TEXTURE8_UNLOCK_RECT)(texture, k));
    }
    check(call1(DEVICE8_SET_VERTEX_SHADER, 0x104));
    check(call2(DEVICE8_SET_TEXTURE, 0, (DWORD)texture));
    set(2, 2);
    set(5, 2);
    set(17, 2);
    set(18, 2);
    for (k = 0; k < COUNT(bias); k++) {
        set(19, bits(bias[k]));
        sample("mip", tri, 6, 8);
    }
    set(19, 0);
    sample("linear", tri, 6, 8);
    set(17, 3);
    for (k = 1; k <= 4; k *= 2) {
        set(21, k);
        sample("aniso", tri, 6, 8);
    }
    set(18, 0);
    sample("aniso.base", tri, 6, 8);
    set(17, 2);
    sample("linear.base", tri, 6, 8);
    check(call2(DEVICE8_SET_TEXTURE, 0, 0));
    SLOT(CALL0, texture, TEXTURE8_RELEASE)(texture);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d8edges: start\r\n");
    start("d3d8edges");
    check(aim(21, NULL));
    check(call2(DEVICE8_SET_RENDER_STATE, 7, 0));
    check(call2(DEVICE8_SET_RENDER_STATE, 22, 1));
    check(call2(DEVICE8_SET_RENDER_STATE, 137, 0));
    set(1, 2);
    set(2, 0);
    set(4, 2);
    set(5, 0);
    colors();
    filters();
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
    put("d3d8edges: end\r\n");
    ExitProcess(42);
}
