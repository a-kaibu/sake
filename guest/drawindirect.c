/*
 * comctl32 の ImageList_DrawIndirect を問うゲスト。構造体の大きさ、画像の中の左上 (xBitmap・yBitmap)、描く大きさ、
 * ILD_ROP の転送の方法ごとに、描いた画面の画素を書く。
 */
#include "imagelist.h"

typedef struct {
    DWORD size;
    HANDLE list;
    int index;
    HDC dc;
    int x;
    int y;
    int cx;
    int cy;
    int from_x;
    int from_y;
    COLORREF back;
    COLORREF fore;
    UINT style;
    DWORD rop;
    DWORD state;
    DWORD frame;
    COLORREF effect;
} PARAMS;

IMPORT BOOL WINAPI ImageList_DrawIndirect(PARAMS *params);
IMPORT BOOL WINAPI ImageList_SetOverlayImage(HANDLE list, int image, int number);

static HANDLE plain;
static HANDLE masked;

static PARAMS base(HANDLE list, DWORD size) {
    PARAMS params = {0};
    params.size = size;
    params.list = list;
    params.dc = screen;
    params.x = 1;
    params.y = 1;
    params.back = CLR_NONE;
    params.fore = CLR_DEFAULT;
    return params;
}

static void shot(const char *name, PARAMS params) {
    int i;
    GdiFlush();
    for (i = 0; i < SCREEN_W * SCREEN_H; i++) {
        shown[i] = 0x00808080u;
    }
    put(name);
    value("size", params.size);
    value("index", (DWORD)params.index);
    value("cx", (DWORD)params.cx);
    value("cy", (DWORD)params.cy);
    value("from_x", (DWORD)params.from_x);
    value("from_y", (DWORD)params.from_y);
    value("style", params.style);
    value("rop", params.rop);
    value("state", params.state);
    newline();
    SetLastError(MARK);
    answer(" draw", (DWORD)ImageList_DrawIndirect(&params));
    GdiFlush();
    rows(" ", shown, SCREEN_W, SCREEN_W, SCREEN_H);
}

static void sizes(HANDLE list) {
    static const DWORD values[6] = {0, 52, 56, 60, 68, 72};
    int i;
    for (i = 0; i < 6; i++) {
        shot("size", base(list, values[i]));
    }
}

static void cut(HANDLE list, UINT style) {
    static const int cuts[6][4] = {{0, 0, 2, 2}, {1, 1, 2, 2}, {2, 0, 0, 0}, {0, 2, 0, 0}, {1, 0, 4, 3}, {-1, -1, 4, 3}};
    int i;
    for (i = 0; i < 6; i++) {
        PARAMS params = base(list, 56);
        params.index = 1;
        params.from_x = cuts[i][0];
        params.from_y = cuts[i][1];
        params.cx = cuts[i][2];
        params.cy = cuts[i][3];
        params.style = style;
        shot("cut", params);
    }
}

static void ropped(HANDLE list, UINT style) {
    static const DWORD rops[4] = {0x00CC0020u, 0x008800C6u, 0x00EE0086u, 0x00660046u};
    int i;
    for (i = 0; i < 4; i++) {
        PARAMS params = base(list, 56);
        params.index = 1;
        params.style = style | 0x40u;
        params.rop = rops[i];
        shot("rop", params);
        params.back = CLR_BACK;
        shot("rop.back", params);
    }
}

static void states(HANDLE list) {
    static const DWORD values[3] = {0, 0x8u, 0x10u};
    int i;
    for (i = 0; i < 3; i++) {
        PARAMS params = base(list, 68);
        params.index = 1;
        params.state = values[i];
        params.frame = 128;
        params.effect = 0x00FF0000u;
        shot("state", params);
    }
}

/* 状態の残りの値。 */
static void more_states(HANDLE list) {
    static const DWORD values[3] = {0x1u, 0x2u, 0x4u};
    int i;
    for (i = 0; i < 3; i++) {
        PARAMS params = base(list, 68);
        params.index = 1;
        params.state = values[i];
        params.frame = 128;
        params.effect = 0x00FF0000u;
        shot("state.more", params);
    }
}

/* ILD_IMAGE・ILD_MASK・ILD_BLEND50 と切り出し・ILD_ROP の組。 */
static void mixed(HANDLE list) {
    static const UINT styles[3] = {0x20u, 0x10u, 0x4u};
    static const DWORD rops[3] = {0x00CC0020u, 0x008800C6u, 0x00660046u};
    int i;
    int j;
    for (i = 0; i < 3; i++) {
        PARAMS params = base(list, 56);
        params.index = 1;
        params.style = styles[i];
        shot("style", params);
        params.from_x = 1;
        params.cx = 4;
        shot("style.cut", params);
        params.back = CLR_BACK;
        shot("style.cut.back", params);
        for (j = 0; j < 3; j++) {
            params = base(list, 56);
            params.index = 1;
            params.style = styles[i] | 0x40u;
            params.rop = rops[j];
            shot("style.rop", params);
        }
    }
}

static void widened(HANDLE list, COLORREF back) {
    PARAMS params = base(list, 56);
    params.index = 1;
    params.from_x = 1;
    params.cx = 4;
    params.back = back;
    shot("cut.back", params);
    params = base(list, 56);
    params.index = 1;
    params.cx = -2;
    shot("negative", params);
    params = base(list, 56);
    params.index = 1;
    params.cy = 5;
    params.from_y = 1;
    shot("tall", params);
}

/* 切り出して描いた後の帯に残る色 (ILD_IMAGE は帯をそのまま出す)。 */
static void leftover(HANDLE list) {
    int i;
    for (i = 0; i < 3; i++) {
        PARAMS params = base(list, 56);
        params.index = i;
        params.style = 0x20u;
        shot("leftover", params);
    }
}

/* 重ねのある切り出し。 */
static void overlaid(HANDLE list) {
    static const int cuts[5][4] = {{0, 0, 0, 0}, {0, 0, 2, 2}, {1, 1, 2, 2}, {1, 0, 4, 3}, {2, 0, 0, 0}};
    int i;
    ImageList_SetOverlayImage(list, 2, 1);
    for (i = 0; i < 5; i++) {
        PARAMS params = base(list, 56);
        params.index = 1;
        params.style = 0x100u;
        params.from_x = cuts[i][0];
        params.from_y = cuts[i][1];
        params.cx = cuts[i][2];
        params.cy = cuts[i][3];
        shot("overlay.cut", params);
    }
}

void entry(void) {
    PARAMS params;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("drawindirect: start\r\n");
    open_screen();
    plain = made(0x20, CX, 0);
    masked = made(0x21, CX, 0);
    sizes(masked);
    cut(plain, 0);
    cut(masked, 0);
    cut(masked, 1);
    ropped(plain, 0);
    ropped(masked, 0);
    ropped(masked, 1);
    states(masked);
    params = base(masked, 56);
    params.index = 3;
    shot("past", params);
    params = base(NULL, 56);
    shot("no.list", params);
    params = base(masked, 56);
    params.dc = NULL;
    shot("no.dc", params);
    params = base(masked, 56);
    params.style = 0x100u;
    params.index = 1;
    shot("overlay.unset", params);
    more_states(masked);
    mixed(plain);
    mixed(masked);
    widened(masked, CLR_BACK);
    widened(masked, CLR_DEFAULT);
    ImageList_SetBkColor(masked, 0x00405060u);
    widened(masked, CLR_DEFAULT);
    widened(masked, CLR_NONE);
    leftover(masked);
    overlaid(masked);
    put("drawindirect: end\r\n");
    ExitProcess(42);
}
