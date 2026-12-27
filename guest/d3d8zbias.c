/* D3DRS_ZBIAS が深度の値に足す量を読む Direct3D 8 のゲスト。 */
#include "d3d8dev.h"

#define SMALL 8u
/* D3DFVF_XYZRHW | D3DFVF_DIFFUSE。 */
#define COLORED 0x44u
#define ZBIAS 47u

/* 四隅の深さが `left` と `right` の四角を色 `color` で描く。 */
static void slope(float left, float right, DWORD color) {
    const DWORD low = bits(-0.5f);
    const DWORD high = bits((float)SMALL - 0.5f);
    const DWORD list[] = {
        low, low,  bits(left), ONE, color, high, low,  bits(right), ONE, color,
        low, high, bits(left), ONE, color, high, high, bits(right), ONE, color,
    };
    draw_up(5, 2, list, 5);
}

/* D16_LOCKABLE の深度の面の (0,0)・(1,0)・(7,7) の値。 */
static void stored(const char *name, void *depth, DWORD bias, float left, float right) {
    DWORD locked[2] = {0, 0};
    DWORD got[4];
    clear(2, 0, ONE, 0);
    render(23, 8);
    render(ZBIAS, bias);
    call0(DEVICE8_BEGIN_SCENE);
    slope(left, right, 0xFF000000u);
    call0(DEVICE8_END_SCENE);
    if (SLOT(CALL3, depth, SURFACE8_LOCK_RECT)(depth, (DWORD)locked, 0, 0x10) != 0) {
        line("unread", bias);
        return;
    }
    got[0] = bias;
    got[1] = *(const WORD *)locked[1];
    got[2] = *(const WORD *)(locked[1] + 2);
    got[3] = *(const WORD *)(locked[1] + 7 * locked[0] + 14);
    SLOT(CALL0, depth, SURFACE8_UNLOCK_RECT)(depth);
    d3d_words(name, bits(left), got, 4);
}

/* 深さ `at` を偏り `bias` で書いた面に、偏り無しで LESS を通る一番大きい深さの語。 */
static void edge(DWORD bias, float at) {
    DWORD locked[2] = {0, 0};
    DWORD low = bits(at - 0.25f < 0.0f ? 0.0f : at - 0.25f);
    DWORD high = bits(at + 0.25f);
    DWORD got[2];
    while (low + 1 < high) {
        DWORD middle = low + (high - low) / 2;
        union {
            DWORD bits;
            float value;
        } both;
        DWORD pixel = 0;
        both.bits = middle;
        clear(3, 0xFF000000u, ONE, 0);
        call0(DEVICE8_BEGIN_SCENE);
        render(23, 8);
        render(ZBIAS, bias);
        slope(at, at, 0xFF000000u);
        render(23, 2);
        render(ZBIAS, 0);
        slope(both.value, both.value, 0xFFFFFFFFu);
        call0(DEVICE8_END_SCENE);
        if (SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10) != 0) {
            line("unread", bias);
            return;
        }
        pixel = *(const DWORD *)locked[1];
        SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
        if ((pixel & 0xFFFFFFu) != 0) {
            low = middle;
        } else {
            high = middle;
        }
    }
    got[0] = bias;
    got[1] = low;
    d3d_words(" edge", bits(at), got, 2);
}

void entry(void) {
    static const DWORD biases[] = {0, 1, 2, 3, 4, 7, 8, 15, 16, 17, 100, 0xFFFFFFFFu};
    static const float depths[] = {0.0f, 0.001f, 0.25f, 0.5f, 0.75f, 1.0f};
    static const float probed[] = {0.001f, 0.5f, 0.99f};
    static const DWORD formats[] = {80, 75, 77};
    void *depth = NULL;
    DWORD i, j, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("SakeZBias");
    render(22, 1);
    render(137, 0);
    render(7, 1);
    call1(DEVICE8_SET_VERTEX_SHADER, COLORED);
    line("aim", SLOT(CALL6, dev, DEVICE8_CREATE_RENDER_TARGET)(dev, SMALL, SMALL, 21, 0, 1, (DWORD)&target));
    line("create", SLOT(CALL5, dev, DEVICE8_CREATE_DEPTH_STENCIL_SURFACE)(dev, SMALL, SMALL, 70, 0, (DWORD)&depth));
    line("set", call2(DEVICE8_SET_RENDER_TARGET, (DWORD)target, (DWORD)depth));
    for (i = 0; i < COUNT(biases); i++) {
        for (j = 0; j < COUNT(depths); j++) {
            stored("flat", depth, biases[i], depths[j], depths[j]);
        }
        stored("steep", depth, biases[i], 0.25f, 0.75f);
        stored("gentle", depth, biases[i], 0.5f, 0.501f);
    }
    for (k = 0; k < COUNT(formats); k++) {
        depth = NULL;
        line("format", formats[k]);
        SLOT(CALL5, dev, DEVICE8_CREATE_DEPTH_STENCIL_SURFACE)(dev, SMALL, SMALL, formats[k], 0, (DWORD)&depth);
        line("set", call2(DEVICE8_SET_RENDER_TARGET, (DWORD)target, (DWORD)depth));
        for (i = 0; i < COUNT(biases); i++) {
            for (j = 0; j < COUNT(probed); j++) {
                edge(biases[i], probed[j]);
            }
        }
    }
    ExitProcess(42);
}
