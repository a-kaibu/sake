/*
 * comctl32 の全ての並びが分け合う作業用のビットマップの大きさを、どの描き方が変えるかを問うゲスト。
 *
 * 16 ビットの並びに帯に入らない大きさを前の色なしで描くと、作業用のビットマップを作り直したときだけ、空いた枠が黒くなる。
 * 8x8 の画像の並びに頼みを一つしてから、4x3 の画像の並びにいろいろな大きさを描き、枠が黒くなったか (1) を見せる。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "imagelist.h"

#define BIG 8

/* 空いた枠の初めの画素が黒いか。 */
static DWORD black(HANDLE list) {
    static DWORD buffer[64 * 64];
    static BITMAPINFO256 info;
    IMAGEINFO strip;
    BITMAP shape;
    HDC dc;
    ImageList_GetImageInfo(list, 0, &strip);
    GetObjectA(strip.image, sizeof(shape), &shape);
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = shape.width;
    info.header.height = -shape.height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    dc = CreateCompatibleDC(NULL);
    GetDIBits(dc, strip.image, 0, (UINT)shape.height, buffer, &info, DIB_RGB_COLORS);
    DeleteDC(dc);
    return buffer[2 * CX] == 0;
}

static HANDLE listed(UINT flags, int cx, int cy, int alpha) {
    HANDLE list = ImageList_Create(cx, cy, flags, 3, 4);
    HBITMAP image = colors(cx * 2, cy, 0, alpha);
    HBITMAP mask = (flags & ILC_MASK) != 0 ? checker(cx * 2, cy) : NULL;
    ImageList_Add(list, image, mask);
    DeleteObject(image);
    if (mask != NULL) {
        DeleteObject(mask);
    }
    return list;
}

typedef struct {
    const char *name;
    int cx;
    int cy;
    COLORREF back;
    COLORREF fore;
    UINT style;
} Ask;

static const Ask ASKS[] = {
    {"plain", 0, 0, CLR_NONE, CLR_NONE, 0x00},
    {"clear", 0, 0, CLR_NONE, CLR_NONE, 0x01},
    {"back", 0, 0, CLR_BACK, CLR_NONE, 0x00},
    {"mask", 0, 0, CLR_NONE, CLR_NONE, 0x10},
    {"image", 0, 0, CLR_NONE, CLR_NONE, 0x20},
    {"half", 0, 0, CLR_NONE, 0x000000FFu, ILD_BLEND50},
    {"half none", 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50},
    {"half back", 0, 0, CLR_BACK, 0x000000FFu, ILD_BLEND50},
    {"half mask", 0, 0, CLR_NONE, 0x000000FFu, ILD_BLEND50 | 0x10u},
    {"quarter", 0, 0, CLR_NONE, 0x000000FFu, ILD_BLEND25},
    {"part", 7, 6, CLR_NONE, 0x000000FFu, ILD_BLEND50},
    {"over", 8, 40, CLR_NONE, 0x000000FFu, ILD_BLEND50},
    {"over none", 8, 40, CLR_NONE, CLR_NONE, ILD_BLEND50},
    {"over plain", 8, 40, CLR_NONE, CLR_NONE, 0x00},
};

#define DRAWS (sizeof(ASKS) / sizeof(ASKS[0]))

static const int SIZES[][2] = {{6, 5}, {7, 6}, {8, 6}, {7, 7}, {8, 8}, {9, 8}, {8, 9}, {8, 40}, {9, 40}};

static void ask(UINT flags, int alpha, DWORD which) {
    DWORD i;
    put(which < DRAWS ? ASKS[which].name : which == DRAWS ? "none" : which == DRAWS + 1 ? "color" : which == DRAWS + 2 ? "remove" : "add");
    value("flags", flags);
    value("alpha", (DWORD)alpha);
    put(" black=");
    for (i = 0; i < sizeof(SIZES) / sizeof(SIZES[0]); i++) {
        HANDLE big = listed(flags, BIG, BIG, alpha);
        HANDLE small = listed(0x10, CX, CY, 0);
        if (which < DRAWS) {
            const Ask *ask = &ASKS[which];
            ImageList_DrawEx(big, 1, screen, 0, 0, ask->cx, ask->cy, ask->back, ask->fore, ask->style);
        } else if (which == DRAWS + 1) {
            ImageList_SetBkColor(big, CLR_BACK);
        } else if (which == DRAWS + 2) {
            ImageList_Remove(big, 0);
        } else if (which == DRAWS + 3) {
            HBITMAP image = colors(BIG, BIG, 0, alpha);
            ImageList_Add(big, image, NULL);
            DeleteObject(image);
        }
        ImageList_DrawEx(small, 0, screen, 0, 0, 0, 0, CLR_NONE, CLR_BACK, ILD_BLEND25);
        ImageList_DrawEx(small, 1, screen, 0, 0, SIZES[i][0], SIZES[i][1], CLR_NONE, CLR_NONE, ILD_BLEND50);
        put(black(small) ? "1" : "0");
        ImageList_Destroy(big);
        ImageList_Destroy(small);
    }
    newline();
}

void entry(void) {
    static const UINT FLAGS[] = {0x00, 0x01, 0x04, 0x05, 0x10, 0x11, 0x18, 0x19, 0x20, 0x21, 0xFE, 0xFF};
    DWORD i;
    DWORD which;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_screen();
    put("imagework: start\r\n");
    for (i = 0; i < sizeof(FLAGS) / sizeof(FLAGS[0]); i++) {
        for (which = 0; which < DRAWS + 4; which++) {
            ask(FLAGS[i], 0, which);
        }
    }
    for (which = 0; which < DRAWS + 4; which++) {
        ask(0x20, 1, which);
        ask(0x21, 1, which);
    }
    put("imagework: end\r\n");
    ExitProcess(42);
}
