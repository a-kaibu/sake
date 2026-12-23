/*
 * comctl32 の画像の並びを作って描く部品 (guest/imageextra.c などの画像の並びのゲストが使う)。
 */
#ifndef SAKE_GUEST_IMAGELIST_H
#define SAKE_GUEST_IMAGELIST_H

#include "out.h"
#include "gdi.h"
#include "rows.h"

typedef struct {
    HBITMAP image;
    HBITMAP mask;
    int unused1;
    int unused2;
    RECT rect;
} IMAGEINFO;

IMPORT HANDLE WINAPI ImageList_Create(int cx, int cy, UINT flags, int initial, int grow);
IMPORT BOOL WINAPI ImageList_Destroy(HANDLE list);
IMPORT int WINAPI ImageList_Add(HANDLE list, HBITMAP image, HBITMAP mask);
IMPORT BOOL WINAPI ImageList_Remove(HANDLE list, int index);
IMPORT COLORREF WINAPI ImageList_SetBkColor(HANDLE list, COLORREF color);
IMPORT COLORREF WINAPI ImageList_GetBkColor(HANDLE list);
IMPORT BOOL WINAPI ImageList_GetIconSize(HANDLE list, int *cx, int *cy);
IMPORT int WINAPI ImageList_GetImageCount(HANDLE list);
IMPORT BOOL WINAPI ImageList_GetImageInfo(HANDLE list, int index, IMAGEINFO *info);
IMPORT BOOL WINAPI ImageList_DrawEx(HANDLE list, int index, HDC dc, int x, int y, int cx, int cy, COLORREF back, COLORREF fore, UINT style);
IMPORT int WINAPI GetDIBits(HDC dc, HBITMAP bitmap, UINT start, UINT lines, void *bits, void *info, UINT usage);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bpp, const void *bits);

#define MARK 1234u
#define CX 4
#define CY 3
#define ILC_MASK 0x0001u
#define CLR_NONE 0xFFFFFFFFu
#define CLR_DEFAULT 0xFF000000u
#define CLR_BACK 0x00203040u
#define SCREEN_W 12
#define ILD_BLEND25 2u
#define ILD_BLEND50 4u
#define SCREEN_H 6

static HDC screen;
static DWORD *shown;

static void value(const char *name, DWORD v) {
    put(" ");
    put(name);
    put("=");
    put_hex(v);
}

static void newline(void) {
    put("\r\n");
}

/* 答えと最後のエラー。 */
static void answer(const char *name, DWORD v) {
    DWORD error = GetLastError();
    put(name);
    value("answer", v);
    if (error != MARK) {
        value("error", error);
    }
    newline();
    SetLastError(MARK);
}

static HBITMAP section(int width, int height, DWORD **bits) {
    BITMAPINFOHEADER header = {sizeof(BITMAPINFOHEADER), 0, 0, 1, 32, BI_RGB, 0, 0, 0, 0, 0};
    header.width = width;
    header.height = -height;
    return CreateDIBSection(NULL, &header, DIB_RGB_COLORS, (LPVOID *)bits, NULL, 0);
}

/* `images` 枚分の色のビットマップ。`alpha` は画素の上の 8 ビットの作り方 (0 なら 0、1 なら 0xFF、2 なら位置で変わる)。 */
static HBITMAP colors(int width, int height, int first, int alpha) {
    DWORD *bits;
    HBITMAP bitmap = section(width, height, &bits);
    int x;
    int y;
    for (y = 0; y < height; y++) {
        for (x = 0; x < width; x++) {
            DWORD image = (DWORD)(first + x / CX);
            DWORD high = alpha == 0 ? 0 : alpha == 1 ? 0xFFu : (DWORD)((x + y) % 4) * 0x55u;
            DWORD color = 0x400000u + image * 0x101000u + (DWORD)y * 0x2000u + (DWORD)(x % CX) * 0x30u;
            if (alpha == 2) {
                /* 混ぜる画素は前もって掛けておく。 */
                color = ((color >> 16 & 0xFFu) * high / 255u) << 16 | ((color >> 8 & 0xFFu) * high / 255u) << 8 | (color & 0xFFu) * high / 255u;
            }
            bits[y * width + x] = high << 24 | color;
        }
    }
    GdiFlush();
    return bitmap;
}

/* 市松のマスク (1 が透ける)。 */
static HBITMAP checker(int width, int height) {
    static BYTE bits[2 * 64];
    int x;
    int y;
    int row = (width + 15) / 16 * 2;
    for (y = 0; y < 2 * 64; y++) {
        bits[y] = 0;
    }
    for (y = 0; y < height; y++) {
        for (x = 0; x < width; x++) {
            if ((x + y) % 2 != 0) {
                bits[y * row + x / 8] |= (BYTE)(0x80 >> x % 8);
            }
        }
    }
    return CreateBitmap(width, height, 1, 1, bits);
}

static void show_strip(const char *name, HBITMAP bitmap, BOOL pixels) {
    static DWORD buffer[64 * 64];
    static BITMAPINFO256 info;
    unsigned char *raw = (unsigned char *)&info;
    BITMAP shape;
    HDC dc;
    DWORD i;
    put(name);
    if (bitmap == NULL) {
        put(" none\r\n");
        return;
    }
    shape.width = shape.height = 0;
    value("got", (DWORD)GetObjectA(bitmap, sizeof(shape), &shape));
    value("w", (DWORD)shape.width);
    value("h", (DWORD)shape.height);
    value("bytes", (DWORD)shape.width_bytes);
    value("bpp", shape.bits_pixel);
    value("bits", shape.bits != NULL);
    newline();
    if (!pixels || shape.width > 64 || shape.height > 64) {
        return;
    }
    for (i = 0; i < sizeof(info); i++) {
        raw[i] = 0;
    }
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = shape.width;
    info.header.height = -shape.height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    dc = CreateCompatibleDC(NULL);
    GetDIBits(dc, bitmap, 0, (UINT)shape.height, buffer, &info, DIB_RGB_COLORS);
    DeleteDC(dc);
    rows(name, buffer, shape.width, shape.width, shape.height);
}

static inline void draw(HANDLE list, int index, int x, int y, int cx, int cy, COLORREF back, COLORREF fore, UINT style, DWORD ground) {
    int i;
    GdiFlush();
    for (i = 0; i < SCREEN_W * SCREEN_H; i++) {
        shown[i] = ground;
    }
    put(" draw");
    value("index", (DWORD)index);
    value("x", (DWORD)x);
    value("cx", (DWORD)cx);
    value("back", back);
    value("fore", fore);
    value("style", style);
    SetLastError(MARK);
    answer("", (DWORD)ImageList_DrawEx(list, index, screen, x, y, cx, cy, back, fore, style));
    GdiFlush();
    rows(" ", shown, SCREEN_W, SCREEN_W, SCREEN_H);
}

/* 幅 `cx` の画像 3 枚の並び。 */
static inline HANDLE made(UINT flags, int cx, int alpha) {
    HANDLE list = ImageList_Create(cx, CY, flags, 3, 2);
    HBITMAP image = colors(cx * 3, CY, 0, alpha);
    HBITMAP mask = (flags & ILC_MASK) != 0 ? checker(cx * 3, CY) : NULL;
    ImageList_Add(list, image, mask);
    DeleteObject(image);
    if (mask != NULL) {
        DeleteObject(mask);
    }
    return list;
}

static inline void image_of(const char *name, HANDLE list) {
    IMAGEINFO info;
    put(name);
    newline();
    if (ImageList_GetImageInfo(list, 0, &info)) {
        show_strip("  image", info.image, TRUE);
    }
}

/* 描く先の画面を作る。 */
static inline void open_screen(void) {
    HBITMAP bitmap;
    screen = CreateCompatibleDC(NULL);
    bitmap = section(SCREEN_W, SCREEN_H, &shown);
    SelectObject(screen, bitmap);
}

#endif
