/* 64×48 の同じ乱数画像で、縦横の倍率ごとに HALFTONE の重みと丸め順を区別する。 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI StretchBlt(HDC dst, int x, int y, int cx, int cy, HDC src, int sx, int sy, int scx, int scy, DWORD rop);
IMPORT int WINAPI SetStretchBltMode(HDC dc, int mode);

static BITMAPINFO256 info;

static HBITMAP dib(LONG w, LONG h, DWORD **bits) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = w;
    info.header.height = -h;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    return CreateDIBSection(NULL, &info, 0, (void **)bits, NULL, 0);
}

void entry(void) {
    static const DWORD scales[][2] = {
        {2, 2}, {2, 4}, {4, 2}, {4, 4}, {3, 5}, {5, 3}, {5, 5},
        {2, 6}, {6, 2}, {5, 6}, {6, 5}, {7, 7}, {8, 8}
    };
    DWORD *s = NULL, *d = NULL;
    DWORD state = 123, i, j;
    HDC src, dst;
    HBITMAP a, b;
    HGDIOBJ old_src, old_dst;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("halftaps: start\r\n");
    src = CreateCompatibleDC(NULL);
    dst = CreateCompatibleDC(NULL);
    a = dib(64, 48, &s);
    b = dib(8, 8, &d);
    if (!src || !dst || !a || !b || !s || !d) ExitProcess(1);
    old_src = SelectObject(src, a);
    old_dst = SelectObject(dst, b);
    if (!old_src || !old_dst || !SetStretchBltMode(dst, 4)) ExitProcess(2);
    for (j = 0; j < 64 * 48; j++) {
        state = state * 1664525u + 1013904223u;
        s[j] = state >> 8;
    }
    for (i = 0; i < sizeof scales / sizeof scales[0]; i++) {
        BOOL ok;
        int ax = (int)scales[i][0], ay = (int)scales[i][1];
        for (j = 0; j < 64; j++) d[j] = 0x11223344;
        ok = StretchBlt(dst, 0, 0, 64 * ax, 48 * ay, src, 0, 0, 64, 48, SRCCOPY);
        if (!GdiFlush()) ExitProcess(3);
        put_hex((DWORD)ax);
        put(" ");
        put_hex((DWORD)ay);
        put(" ");
        put_hex((DWORD)ok);
        /* 上端と対角線で、列の位相と行をまたぐ丸めの両方を読む。 */
        for (j = 0; j < 8; j++) {
            put(" ");
            put_hex(d[j]);
        }
        for (j = 1; j < 8; j++) {
            put(" ");
            put_hex(d[9 * j]);
        }
        put("\r\n");
    }
    SelectObject(src, old_src);
    SelectObject(dst, old_dst);
    DeleteObject(a);
    DeleteObject(b);
    DeleteDC(src);
    DeleteDC(dst);
    put("halftaps: ok\r\n");
    ExitProcess(42);
}
