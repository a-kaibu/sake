/* 1bpp DIB での SetPixel とペンの色の変換の比較 — 同じ色の掃引を両経路で。 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, void *p);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT DWORD WINAPI SetPixel(HDC dc, int x, int y, DWORD color);
IMPORT DWORD WINAPI SetPixelV(HDC dc, int x, int y, DWORD color);

static BITMAPINFO256 info;

static HBITMAP dib1(LONG width, LONG height, BYTE **out) {
    RGBQUAD *pal = info.colors;
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = -height;
    info.header.planes = 1;
    info.header.bit_count = 1;
    info.header.compression = BI_RGB;
    info.header.size_image = 0;
    info.header.x_per_meter = 0;
    info.header.y_per_meter = 0;
    info.header.clr_used = 2;
    info.header.clr_important = 0;
    pal[0].blue = 0; pal[0].green = 0; pal[0].red = 0; pal[0].reserved = 0;
    pal[1].blue = 255; pal[1].green = 255; pal[1].red = 255; pal[1].reserved = 0;
    return CreateDIBSection(NULL, &info, 0, (void **)out, NULL, 0);
}

void entry(void) {
    HDC dstdc;
    HBITMAP dstbmp;
    BYTE *dstbits = NULL;
    int i;
    int x;
    int y;
    static const DWORD colors[] = {
        0x00ffffff, 0x00fefefe, 0x00f0f0f0, 0x00e0e0e0,
        0x00c8c8c8, 0x00b0b0b0, 0x00a0a0a0, 0x00808080,
        0x00606060, 0x00404040, 0x00ffff80, 0x0080ffff,
    };
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdi1sp: start\r\n");
    dstbmp = dib1(32, 48, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    /* 色 i: 行 i に SetPixel、行 12+i に SetPixelV、行 24+i にペン。x は 2-20 */
    for (i = 0; i < 4 * 48; i++) { dstbits[i] = 0; }
    for (i = 0; i < 12; i++) {
        HGDIOBJ pen;
        HGDIOBJ old;
        for (x = 2; x <= 20; x++) {
            SetPixel(dstdc, x, i, colors[i]);
        }
        for (x = 2; x <= 20; x++) {
            SetPixelV(dstdc, x, 12 + i, colors[i]);
        }
        pen = CreatePen(0, 1, colors[i]);
        old = SelectObject(dstdc, pen);
        MoveToEx(dstdc, 2, 24 + i, NULL);
        LineTo(dstdc, 21, 24 + i);
        SelectObject(dstdc, old);
        DeleteObject(pen);
    }
    for (y = 0; y < 36; y++) {
        put("  ");
        for (x = 0; x < 32; x++) {
            int byte = dstbits[y * 4 + x / 8];
            put((byte & (0x80 >> (x % 8))) ? "1" : "0");
        }
        put("\r\n");
    }
    for (i = 0; i < 12; i++) {
        put("c");
        put_hex((DWORD)i);
        put(" ");
        put_hex(colors[i]);
        put("\r\n");
    }
    put("gdi1sp: end\r\n");
    ExitProcess(42);
}
