/*
 * comctl32 の画像の並びを混ぜて描くときの、色の端数、枠の位置と描く順、上の 8 ビットを問うゲスト。
 *
 * - `ramp.<印>`: 5 ビットの全ての値の画素と、いろいろな前の色の、二つの割合。
 * - `origin.<印>`: 幅と番号ごとの、前の色なしで混ぜた後のマスクの帯。
 * - `order.<印>`: 枠の下や右へはみ出す大きさで混ぜた後の画面と帯。
 * - `alpha.<印>`: 上の 8 ビットのある画像を、前の色なしで混ぜた画面。
 * - `back.<印>`: 背景の色を決めた並びを、前の色なしで混ぜた画面。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "imagelist.h"

#define WIDE 40
#define TALL 8

static HBITMAP canvas;
static DWORD *cells;

/* `ground` で塗った画面に描いて、写した画面を見せる。 */
static void paint(HANDLE list, int index, int cx, int cy, COLORREF fore, UINT style, DWORD ground) {
    int i;
    GdiFlush();
    for (i = 0; i < WIDE * TALL; i++) {
        /* 描く先の画素は横の位置で変える。 */
        cells[i] = ground + (DWORD)(i % WIDE) * 0x00050301u;
    }
    put(" paint");
    value("index", (DWORD)index);
    value("cx", (DWORD)cx);
    value("cy", (DWORD)cy);
    value("fore", fore);
    value("style", style);
    SetLastError(MARK);
    answer("", (DWORD)ImageList_DrawEx(list, index, screen, 1, 1, cx, cy, CLR_NONE, fore, style));
    show_strip("  screen", canvas, TRUE);
}

static void strips_of(HANDLE list) {
    IMAGEINFO info;
    if (ImageList_GetImageInfo(list, 0, &info)) {
        show_strip("  image", info.image, TRUE);
        show_strip("  mask", info.mask, TRUE);
    }
}

/* 横に 5 ビットの値が全て並ぶ画像。 */
static HBITMAP ramp(void) {
    DWORD *bits;
    HBITMAP bitmap = section(32, CY, &bits);
    DWORD x;
    for (x = 0; x < 32; x++) {
        bits[x] = x * 0x080808u;
        bits[32 + x] = x * 8u << 16 | (31u - x) * 8u << 8 | x * 5u % 32u * 8u;
        bits[64 + x] = (x & 1u) * 0xFF0000u | (x >> 1 & 1u) * 0xFF00u | (x >> 2 & 1u) * 0xFFu;
    }
    GdiFlush();
    return bitmap;
}

static void ramps(UINT flags) {
    static const COLORREF FORES[] = {0x00000000u, 0x00FFFFFFu, 0x00080808u, 0x00181008u, 0x0050A8F8u, 0x00BF3F7Fu, 0x00010203u, CLR_NONE, CLR_NONE};
    HANDLE list = ImageList_Create(32, CY, flags, 3, 2);
    HBITMAP image = ramp();
    DWORD i;
    put("ramp");
    value("flags", flags);
    newline();
    ImageList_Add(list, image, NULL);
    DeleteObject(image);
    for (i = 0; i < sizeof(FORES) / sizeof(FORES[0]); i++) {
        paint(list, 0, 0, 0, FORES[i], ILD_BLEND50, 0x00102030u);
        /* 4 ビットの並びが覚えた色表を作り直させる。 */
        paint(list, 0, 1, 1, 0x00123456u, ILD_BLEND50, 0x00102030u);
        paint(list, 0, 0, 0, FORES[i], ILD_BLEND25, 0x00102030u);
        paint(list, 0, 1, 1, 0x00123456u, ILD_BLEND50, 0x00102030u);
    }
    ImageList_Destroy(list);
}

static HANDLE filled(UINT flags, int cx, int initial, int count, int alpha) {
    HANDLE list = ImageList_Create(cx, CY, flags, initial, 4);
    HBITMAP image = colors(cx * count, CY, 0, alpha);
    ImageList_Add(list, image, NULL);
    DeleteObject(image);
    return list;
}

static void origins(UINT flags) {
    int cx;
    int count;
    put("origin");
    value("flags", flags);
    newline();
    for (cx = 3; cx <= 6; cx += cx == 3 ? 2 : 1) {
        for (count = 1; count <= 5; count++) {
            HANDLE list = filled(flags, cx, 8, count, 0);
            paint(list, 0, 0, 0, CLR_NONE, ILD_BLEND50, 0x00C0D0E0u);
            strips_of(list);
            ImageList_Destroy(list);
        }
    }
}

static void orders(UINT flags) {
    typedef struct {
        int count;
        int index;
        int cx;
        int cy;
        COLORREF fore;
        UINT style;
    } Ask;
    static const Ask ASKS[] = {
        {4, 0, 4, 6, 0x000000FFu, ILD_BLEND50},
        {4, 0, 5, 6, 0x000000FFu, ILD_BLEND25},
        {4, 1, 4, 5, 0x0000FFFFu, ILD_BLEND50},
        {4, 3, 6, 3, 0x000000FFu, ILD_BLEND50},
        {4, 3, 6, 5, 0x000000FFu, ILD_BLEND25},
        {4, 3, 6, 3, CLR_NONE, ILD_BLEND50},
        {4, 0, 4, 6, CLR_NONE, ILD_BLEND50},
        {3, 0, 4, 3, 0x000000FFu, ILD_BLEND50},
        {3, 2, 5, 3, 0x000000FFu, ILD_BLEND50},
        {1, 0, 12, 3, CLR_NONE, ILD_BLEND50},
        {1, 0, 12, 3, 0x0000FF00u, ILD_BLEND50},
    };
    DWORD i;
    put("order");
    value("flags", flags);
    newline();
    for (i = 0; i < sizeof(ASKS) / sizeof(ASKS[0]); i++) {
        const Ask *ask = &ASKS[i];
        HANDLE list = filled(flags, CX, 8, ask->count, 0);
        paint(list, ask->index, ask->cx, ask->cy, ask->fore, ask->style, 0x00102030u);
        strips_of(list);
        ImageList_Destroy(list);
    }
}

static void alphas(UINT flags) {
    static const UINT STYLES[] = {ILD_BLEND50, ILD_BLEND50 | 0x10u, ILD_BLEND50 | 0x20u};
    int alpha;
    DWORD i;
    put("alpha");
    value("flags", flags);
    newline();
    for (alpha = 1; alpha <= 2; alpha++) {
        for (i = 0; i < sizeof(STYLES) / sizeof(STYLES[0]); i++) {
            HANDLE list = filled(flags, CX, 3, 2, alpha);
            paint(list, 1, 0, 0, CLR_NONE, STYLES[i], 0x77A0B0C0u);
            ImageList_SetBkColor(list, 0x00203040u);
            paint(list, 1, 0, 0, CLR_NONE, STYLES[i], 0x77A0B0C0u);
            strips_of(list);
            ImageList_Destroy(list);
        }
    }
}

/* 背景の色を決めた並びを、前の色なしと、背景の色と同じ前の色で混ぜる。 */
static void backs(UINT flags) {
    static const COLORREF BACKS[] = {0x00203040u, 0x00FF8040u, CLR_NONE, 0x00203040u};
    HANDLE list = filled(flags, CX, 3, 2, 0);
    DWORD i;
    put("back");
    value("flags", flags);
    newline();
    for (i = 0; i < sizeof(BACKS) / sizeof(BACKS[0]); i++) {
        ImageList_SetBkColor(list, BACKS[i]);
        paint(list, 1, 0, 0, CLR_NONE, ILD_BLEND50, 0x00A0B0C0u);
        paint(list, 1, 0, 0, CLR_NONE, ILD_BLEND25, 0x00A0B0C0u);
        paint(list, 0, 0, 0, 0x00203040u, ILD_BLEND25, 0x00A0B0C0u);
        paint(list, 1, 6, 5, CLR_NONE, ILD_BLEND50, 0x00A0B0C0u);
    }
    strips_of(list);
    ImageList_Destroy(list);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    screen = CreateCompatibleDC(NULL);
    canvas = section(WIDE, TALL, &cells);
    SelectObject(screen, canvas);
    put("imageramp: start\r\n");
    ramps(0x04);
    ramps(0x10);
    origins(0x05);
    origins(0x11);
    orders(0x10);
    orders(0x11);
    orders(0x04);
    orders(0x05);
    orders(0x20);
    alphas(0x21);
    alphas(0x20);
    alphas(0xFF);
    backs(0x04);
    backs(0x05);
    backs(0x10);
    backs(0x11);
    backs(0x20);
    backs(0x21);
    put("imageramp: end\r\n");
    ExitProcess(42);
}
