/* 1bpp DIB でのペンの色の変換 — 色ごとに 1 行ずつ、黒領域と白領域に水平線。 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, void *p);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);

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
        0x00fefefe, 0x00fffffe, 0x00feffff, 0x00f0f0f0,
        0x00ffff80, 0x0080ffff, 0x00ff80ff, 0x00c0ffc0,
        0x00ffc0c0, 0x00c0c0ff, 0x00e0e0e0, 0x00ffffff,
    };
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdi1pen: start\r\n");
    dstbmp = dib1(32, 24, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    /* 行 0-11 は黒、行 12-23 は白。色 i は黒の行 i と白の行 12+i に x2-20 の線。 */
    for (i = 0; i < 4 * 24; i++) { dstbits[i] = (i / 4 < 12) ? 0 : 0xff; }
    for (i = 0; i < 12; i++) {
        HGDIOBJ pen = CreatePen(0, 1, colors[i]);
        HGDIOBJ old = SelectObject(dstdc, pen);
        MoveToEx(dstdc, 2, i, NULL);
        LineTo(dstdc, 21, i);
        MoveToEx(dstdc, 2, 12 + i, NULL);
        LineTo(dstdc, 21, 12 + i);
        SelectObject(dstdc, old);
        DeleteObject(pen);
    }
    for (y = 0; y < 24; y++) {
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
    put("gdi1pen: end\r\n");
    ExitProcess(42);
}
