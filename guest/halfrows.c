/* 64×48 の HALFTONE で新しい色が現れる行を変え、左上の補間を調べる。 */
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
    /* 先頭で色を増やす行数、列に詰める追加色数、別に色を置く行、その色数。 */
    static const struct { DWORD rows, packed, y, extra; } samples[] = {
        {36, 0, 0, 0}, {37, 0, 0, 0}, {36, 0, 47, 1}, {36, 0, 35, 1},
        {0, 144, 13, 1}, {0, 144, 14, 1}, {0, 143, 14, 2}, {0, 143, 15, 2},
        {0, 144, 14, 2}, {0, 143, 14, 1}
    };
    DWORD *s = NULL, *d = NULL;
    HDC src, dst;
    HBITMAP a, b;
    HGDIOBJ old_src, old_dst;
    DWORD i, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("halfrows: start\r\n");
    src = CreateCompatibleDC(NULL);
    dst = CreateCompatibleDC(NULL);
    a = dib(64, 48, &s);
    b = dib(3, 3, &d);
    if (!src || !dst || !a || !b || !s || !d) ExitProcess(1);
    old_src = SelectObject(src, a);
    old_dst = SelectObject(dst, b);
    if (!old_src || !old_dst || !SetStretchBltMode(dst, 4)) ExitProcess(2);
    for (i = 0; i < sizeof samples / sizeof samples[0]; i++) {
        BOOL ok;
        DWORD y = samples[i].y;
        for (j = 0; j < 64 * 48; j++) s[j] = 0;
        s[1] = 0xff;
        s[64] = 0xff00;
        s[65] = 0xff0000;
        for (j = 2; j < samples[i].rows; j++) s[64 * j + 2] = 0x400001 + j * 4;
        for (j = 0; j < samples[i].packed; j++)
            s[j + 2 + (j >= 62 ? 2 : 0)] = 0x300001 + j * 4;
        for (j = 0; j < samples[i].extra; j++) s[64 * y + 8 + j] = 0x500001 + j * 4;
        for (j = 0; j < 9; j++) d[j] = 0x11223344;
        ok = StretchBlt(dst, 0, 0, 128, 96, src, 0, 0, 64, 48, SRCCOPY);
        if (!GdiFlush()) ExitProcess(3);
        put_hex(samples[i].rows);
        put(" ");
        put_hex(samples[i].packed);
        put(" ");
        put_hex(y);
        put(" ");
        put_hex(samples[i].extra);
        put(" ");
        put_hex((DWORD)ok);
        for (j = 0; j < 9; j++) {
            put(" ");
            put_hex(d[j]);
        }
        put("\r\n");
    }
    SelectObject(src, old_src);
    SelectObject(dst, old_dst);
    DeleteObject(a);
    DeleteObject(b);
    DeleteDC(src);
    DeleteDC(dst);
    put("halfrows: ok\r\n");
    ExitProcess(42);
}
