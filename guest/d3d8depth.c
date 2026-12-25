/* 固定できる深度の面 (D3DFMT_D16_LOCKABLE) を読み書きする Direct3D 8 のゲスト。 */
#include "d3d8dev.h"

#define SMALL 8u
/* D3DFVF_XYZRHW | D3DFVF_DIFFUSE。 */
#define COLORED 0x44u

/* 深度の面の左上の 4 つの語 (16 ビットの値 8 個) と、全体の要約。 */
static void shown(const char *name, void *depth) {
    DWORD locked[2] = {0, 0};
    DWORD got[7];
    DWORD y, x;
    DWORD hr = SLOT(CALL3, depth, SURFACE8_LOCK_RECT)(depth, (DWORD)locked, 0, 0x10);
    line(name, hr);
    if (hr != 0) {
        return;
    }
    got[0] = locked[0];
    got[1] = *(const DWORD *)locked[1];
    got[2] = *(const DWORD *)(locked[1] + 4);
    got[3] = *(const DWORD *)(locked[1] + 3 * locked[0] + 4);
    got[4] = *(const DWORD *)(locked[1] + 5 * locked[0] + 8);
    got[5] = *(const DWORD *)(locked[1] + 7 * locked[0] + 12);
    got[6] = FNV_BASIS;
    for (y = 0; y < SMALL; y++) {
        const WORD *row = (const WORD *)(locked[1] + y * locked[0]);
        for (x = 0; x < SMALL; x++) {
            DWORD value = row[x];
            got[6] = digest(got[6], &value, 1);
        }
    }
    d3d_words(" depth", 0, got, 7);
    line(" unlock", SLOT(CALL0, depth, SURFACE8_UNLOCK_RECT)(depth));
}

/* 左上から右下へ深さの変わる四角を、色 `color` で描く。 */
static DWORD slope(float near, float far, DWORD color) {
    const DWORD low = bits(-0.5f);
    const DWORD high = bits((float)SMALL - 0.5f);
    const DWORD list[] = {
        low, low,  bits(near), ONE, color, high, low,  bits(far), ONE, color,
        low, high, bits(near), ONE, color, high, high, bits(far), ONE, color,
    };
    call1(DEVICE8_SET_VERTEX_SHADER, COLORED);
    return draw_up(5, 2, list, 5);
}

void entry(void) {
    static const DWORD formats[] = {70, 75, 77, 80};
    static const float clears[] = {0.0f, 0.25f, 0.5f, 1.0f, 0.333333f, 0.999999f};
    void *depth = NULL;
    void *other = NULL;
    DWORD locked[2] = {0, 0};
    DWORD got[8];
    DWORD i, y, x;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("SakeDepth");
    render(22, 1);
    render(137, 0);
    for (i = 0; i < sizeof formats / sizeof formats[0]; i++) {
        other = NULL;
        line("format", formats[i]);
        line(" create", SLOT(CALL5, dev, DEVICE8_CREATE_DEPTH_STENCIL_SURFACE)(dev, SMALL, SMALL, formats[i], 0, (DWORD)&other));
        if (other == NULL) {
            continue;
        }
        line(" lock", SLOT(CALL3, other, SURFACE8_LOCK_RECT)(other, (DWORD)locked, 0, 0));
        SLOT(CALL0, other, SURFACE8_UNLOCK_RECT)(other);
        SLOT(CALL0, other, SURFACE8_RELEASE)(other);
    }
    line("create", SLOT(CALL5, dev, DEVICE8_CREATE_DEPTH_STENCIL_SURFACE)(dev, SMALL, SMALL, 70, 0, (DWORD)&depth));
    line("aim", SLOT(CALL6, dev, DEVICE8_CREATE_RENDER_TARGET)(dev, SMALL, SMALL, 21, 0, 1, (DWORD)&target));
    line("set", call2(DEVICE8_SET_RENDER_TARGET, (DWORD)target, (DWORD)depth));
    for (i = 0; i < sizeof clears / sizeof clears[0]; i++) {
        line("clear", clear(2, 0, bits(clears[i]), 0));
        shown(" cleared", depth);
    }
    clear(3, 0, ONE, 0);
    render(7, 1);
    render(23, 4);
    call0(DEVICE8_BEGIN_SCENE);
    line("draw", slope(0.1f, 0.9f, 0xFF112233u));
    call0(DEVICE8_END_SCENE);
    shown("drawn", depth);
    /* 書いた値が次の描画の深さの検査に使われる。 */
    line("write", SLOT(CALL3, depth, SURFACE8_LOCK_RECT)(depth, (DWORD)locked, 0, 0));
    for (y = 0; y < SMALL; y++) {
        WORD *row = (WORD *)(locked[1] + y * locked[0]);
        for (x = 0; x < SMALL; x++) {
            row[x] = (WORD)(y < 4 ? 0x0000 : 0xFFFF);
        }
    }
    SLOT(CALL0, depth, SURFACE8_UNLOCK_RECT)(depth);
    clear(1, 0xFF000000u, ONE, 0);
    call0(DEVICE8_BEGIN_SCENE);
    slope(0.5f, 0.5f, 0xFFFFFFFFu);
    call0(DEVICE8_END_SCENE);
    SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10);
    for (y = 0; y < SMALL; y++) {
        got[y] = *(const DWORD *)(locked[1] + y * locked[0]);
    }
    SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
    d3d_words("tested", 0, got, 8);
    shown("after", depth);
    put("d3d8depth: end\r\n");
    ExitProcess(42);
}
