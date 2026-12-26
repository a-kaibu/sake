/* 64×48 の先頭に148色を置き、もう一色の位置と値だけを変える。 */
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
    static const struct { DWORD index, color; } samples[] = {
        {148, 0}, {148, 0x8090ab}, {895, 0x8090ab}, {896, 0x8090ab},
        {3071, 0x8090ab}, {148, 0x010000}, {148, 0x010001}, {148, 0x020002},
        {148, 0x030303}, {148, 0x040404}
    };
    DWORD *s = NULL, *d = NULL;
    HDC src, dst;
    HBITMAP a, b;
    HGDIOBJ old_src, old_dst;
    DWORD i, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("halfposition: start\r\n");
    src = CreateCompatibleDC(NULL);
    dst = CreateCompatibleDC(NULL);
    a = dib(64, 48, &s);
    b = dib(3, 3, &d);
    if (!src || !dst || !a || !b || !s || !d) ExitProcess(1);
    old_src = SelectObject(src, a);
    old_dst = SelectObject(dst, b);
    if (!old_src || !old_dst || !SetStretchBltMode(dst, 4)) ExitProcess(2);
    for (i = 0; i < 64 * 48; i++) s[i] = i < 148 ? 0x010000u + i : 0;
    s[0] = 0;
    s[1] = 0xff;
    s[64] = 0xff00;
    s[65] = 0xff0000;
    for (i = 0; i < sizeof samples / sizeof samples[0]; i++) {
        DWORD k = samples[i].index;
        BOOL ok;
        s[k] = samples[i].color;
        for (j = 0; j < 9; j++) d[j] = 0x11223344;
        ok = StretchBlt(dst, 0, 0, 128, 96, src, 0, 0, 64, 48, SRCCOPY);
        if (!GdiFlush()) ExitProcess(3);
        put_hex(k);
        put(" ");
        put_hex(s[k]);
        put(" ");
        put_hex((DWORD)ok);
        for (j = 0; j < 9; j++) {
            put(" ");
            put_hex(d[j]);
        }
        put("\r\n");
        s[k] = 0;
    }
    SelectObject(src, old_src);
    SelectObject(dst, old_dst);
    DeleteObject(a);
    DeleteObject(b);
    DeleteDC(src);
    DeleteDC(dst);
    put("halfposition: ok\r\n");
    ExitProcess(42);
}
