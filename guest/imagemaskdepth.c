/*
 * comctl32 の ImageList_AddMasked へ、24 と 32 ビットの他のビットマップを渡したときの透かし方を問うゲスト。
 * 1・4・8 ビット (色表) と 16 ビット (5-5-5) の DIB セクションと、画面の DDB を渡し、色表にある色、無い色、
 * 同じ色が二つある色表、CLR_DEFAULT で透かして、答えと並びの帯とマスクの画素と、呼んだ後の元の画素を書く。
 */
#include "imagelist.h"

IMPORT int WINAPI ImageList_AddMasked(HANDLE list, HBITMAP image, COLORREF mask);
IMPORT HDC WINAPI GetDC(HANDLE window);
IMPORT COLORREF WINAPI GetNearestColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);

#define WIDE (CX * 2)
#define MAGENTA 0x00FF00FFu

/* 色表の色 (0x00RRGGBB)。2 番と 5 番は同じ色。 */
static const DWORD TABLE[8] = {0x000000u, 0xFF00FFu, 0x336699u, 0xFFFFFFu, 0x808080u, 0x336699u, 0x00FF00u, 0xFF01FFu};

static const DWORD *table = TABLE;

static HBITMAP indexed(int depth) {
    static BITMAPINFO256 info;
    BYTE *bits;
    HBITMAP bitmap;
    int stride = (WIDE * depth + 31) / 32 * 4;
    int colors = depth == 1 ? 2 : 8;
    int x, y, i;
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = WIDE;
    info.header.height = -CY;
    info.header.planes = 1;
    info.header.bit_count = (WORD)depth;
    info.header.clr_used = (DWORD)colors;
    for (i = 0; i < colors; i++) {
        info.colors[i].blue = (BYTE)table[i];
        info.colors[i].green = (BYTE)(table[i] >> 8);
        info.colors[i].red = (BYTE)(table[i] >> 16);
        info.colors[i].reserved = 0;
    }
    bitmap = CreateDIBSection(NULL, &info, DIB_RGB_COLORS, (LPVOID *)&bits, NULL, 0);
    for (y = 0; y < CY; y++) {
        for (x = 0; x < WIDE; x++) {
            int index = (x + y * 3 + 1) % colors;
            BYTE *at = bits + y * stride + x * depth / 8;
            if (depth == 8) {
                *at = (BYTE)index;
            } else if (depth == 4) {
                *at |= (BYTE)(index << (x % 2 == 0 ? 4 : 0));
            } else {
                *at |= (BYTE)(index << (7 - x % 8));
            }
        }
    }
    GdiFlush();
    return bitmap;
}

static HBITMAP high_color(void) {
    static const WORD PIXELS[4] = {0x7C1Fu, 0x0000u, 0x3192u, 0x7FFFu};
    BITMAPINFOHEADER header = {sizeof(BITMAPINFOHEADER), 0, 0, 1, 16, BI_RGB, 0, 0, 0, 0, 0};
    WORD *bits;
    HBITMAP bitmap;
    int x, y;
    header.width = WIDE;
    header.height = -CY;
    bitmap = CreateDIBSection(NULL, &header, DIB_RGB_COLORS, (LPVOID *)&bits, NULL, 0);
    for (y = 0; y < CY; y++) {
        for (x = 0; x < WIDE; x++) {
            bits[y * WIDE + x] = PIXELS[(x + y) % 4];
        }
    }
    GdiFlush();
    return bitmap;
}

static HBITMAP device(void) {
    HDC window = GetDC(NULL);
    HDC memory = CreateCompatibleDC(window);
    HBITMAP bitmap = CreateCompatibleBitmap(window, WIDE, CY);
    HGDIOBJ before = SelectObject(memory, bitmap);
    int x, y;
    for (y = 0; y < CY; y++) {
        for (x = 0; x < WIDE; x++) {
            DWORD color = TABLE[(x + y) % 8];
            SetPixel(memory, x, y, (color & 0xFFu) << 16 | (color & 0xFF00u) | color >> 16);
        }
    }
    SelectObject(memory, before);
    DeleteDC(memory);
    return bitmap;
}

/* 色表の DIB を選んだ DC の背景の色を `key` にして、白黒のビットマップへ写す (comctl32 を通さない)。 */
static void blit(int depth, COLORREF key) {
    HBITMAP image = indexed(depth);
    HBITMAP mono = CreateBitmap(WIDE, CY, 1, 1, NULL);
    HDC from = CreateCompatibleDC(NULL);
    HDC to = CreateCompatibleDC(NULL);
    HGDIOBJ source = SelectObject(from, image);
    HGDIOBJ target = SelectObject(to, mono);
    put("blit");
    value("bits", (DWORD)depth);
    value("key", key);
    value("near", GetNearestColor(from, key));
    newline();
    SetBkColor(from, key);
    BitBlt(to, 0, 0, WIDE, CY, from, 0, 0, SRCCOPY);
    SelectObject(to, target);
    SelectObject(from, source);
    show_strip("  mono", mono, TRUE);
    DeleteDC(from);
    DeleteDC(to);
    DeleteObject(mono);
    DeleteObject(image);
}

static void added(const char *name, HBITMAP image, COLORREF key, UINT flags) {
    HANDLE list = ImageList_Create(CX, CY, flags, 1, 1);
    IMAGEINFO info;
    put(name);
    value("flags", flags);
    value("key", key);
    newline();
    SetLastError(MARK);
    answer(" add", (DWORD)ImageList_AddMasked(list, image, key));
    GdiFlush();
    answer(" count", (DWORD)ImageList_GetImageCount(list));
    if (ImageList_GetImageInfo(list, 0, &info)) {
        show_strip("  image", info.image, TRUE);
        show_strip("  mask", info.mask, TRUE);
    }
    show_strip("  source", image, TRUE);
    DeleteObject(image);
    ImageList_Destroy(list);
}

void entry(void) {
    static const int DEPTHS[3] = {1, 4, 8};
    static const DWORD KEYS[4] = {MAGENTA, CLR_DEFAULT, 0x00996633u, 0x00FE02FDu};
    static const DWORD HIGH_KEYS[3] = {MAGENTA, 0x00F800F8u, 0x00936231u};
    int d, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imagemaskdepth: start\r\n");
    for (d = 0; d < 3; d++) {
        for (k = 0; k < 4; k++) {
            put("depth");
            value("bits", (DWORD)DEPTHS[d]);
            newline();
            added("indexed", indexed(DEPTHS[d]), KEYS[k], 0x21u);
        }
    }
    for (k = 0; k < 3; k++) {
        added("high", high_color(), HIGH_KEYS[k], 0x21u);
    }
    for (k = 0; k < 3; k++) {
        added("device", device(), KEYS[k], 0x21u);
    }
    added("device.list8", indexed(8), MAGENTA, 0x09u);
    added("device.list4", indexed(4), MAGENTA, 0x05u);
    {
        static const COLORREF PROBES[8] = {0x00FF00FFu, 0x00996633u, 0x00FFFFFFu, 0x00808080u, 0x0000FF00u, 0x00FF01FFu, 0x00000080u, 0x00563412u};
        static const DWORD OTHER[8] = {0x123456u, 0x336699u, 0x800000u, 0xFF00FFu, 0x000000u, 0x808080u, 0xFFFFFFu, 0x563412u};
        for (d = 0; d < 2; d++) {
            table = d == 0 ? TABLE : OTHER;
            for (k = 0; k < 8; k++) {
                value("table", (DWORD)d);
                newline();
                blit(8, PROBES[k]);
                added("probe", indexed(8), PROBES[k], 0x21u);
                blit(4, PROBES[k]);
            }
        }
    }
    put("imagemaskdepth: end\r\n");
    ExitProcess(42);
}
