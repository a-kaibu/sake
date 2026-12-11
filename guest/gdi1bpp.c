/* 1bpp DIB の色の変換 — どの色が黒 (0) 白 (1) になるかを実機で測る。
   白の既定ブラシで全面を白くしてから、色ごとに 1 画素ずつペンで点を打ち、
   残った白の位置から変換を読む。 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
IMPORT BOOL WINAPI Rectangle(HDC dc, int left, int top, int right, int bottom);
IMPORT HGDIOBJ WINAPI CreateSolidBrush(DWORD color);
IMPORT BOOL WINAPI SetPixelV(HDC dc, int x, int y, DWORD color);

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
    static const DWORD colors[] = {
        0x00000000, 0x00ffffff, 0x00808080, 0x007f7f7f, 0x00818181,
        0x009ecbd1, 0x00f06be7, 0x0083c689, 0x00d986de, 0x00ae71e8,
        0x00ff0000, 0x0000ff00, 0x000000ff, 0x0000ffff, 0x00ff00ff, 0x00ffff00,
        0x00404040, 0x00c0c0c0, 0x00000080, 0x00008000,
    };
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdi1bpp: start\r\n");
    dstbmp = dib1(32, 8, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    for (i = 0; i < 4 * 8; i++) { dstbits[i] = 0; }
    /* 全面を白に — SetPixelV で白を全面に */
    for (i = 0; i < 20; i++) {
        int x = i % 8;
        int y = i / 8;
        /* 各画素をいったん白でクリアしてから対象色で打つ — 背景は黒 (0)。
           結果のビットが 1 なら白変換、0 なら黒変換。まず色で直接打つ。 */
        {
            DWORD used = SetPixelV(dstdc, x * 2, y, colors[i]);
            put("u");
            put_hex((DWORD)i);
            put(" ");
            put_hex(used);
            put("\r\n");
        }
    }
    /* 生ビットを出す — stride は 4 バイト */
    for (i = 0; i < 8; i++) {
        int y = i;
        int x;
        put("  ");
        for (x = 0; x < 32; x++) {
            int byte = dstbits[y * 4 + x / 8];
            put((byte & (0x80 >> (x % 8))) ? "1" : "0");
        }
        put("\r\n");
    }
    /* 各色をhexで */
    for (i = 0; i < 20; i++) {
        put("c");
        put_hex((DWORD)i);
        put(" ");
        put_hex(colors[i]);
        put("\r\n");
    }
    put("gdi1bpp: end\r\n");
    ExitProcess(42);
}
