/* HALFTONE の整数倍の拡大で、元の大きさと色の置き方を変えて、複製か補間かと全画素の値を調べる掃引。 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI StretchBlt(HDC dst, int x, int y, int cx, int cy, HDC src, int sx, int sy, int scx, int scy, DWORD rop);
IMPORT int WINAPI SetStretchBltMode(HDC dc, int mode);

static BITMAPINFO256 info;
static DWORD state = 1;

static DWORD next(DWORD below) {
    state = state * 1664525u + 1013904223u;
    return (state >> 8) % below;
}

static HBITMAP dib(LONG w, LONG h, DWORD **bits) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = w;
    info.header.height = -h;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    return CreateDIBSection(NULL, &info, 0, (void **)bits, NULL, 0);
}

static DWORD color(DWORD kind, DWORD n) {
    if (kind == 0) return 0x300001 + n * 4;
    /* 赤と青が等しく下位2ビットだけ違う色を混ぜる。 */
    if (kind == 1) return (n & 1) ? 0x400040 + (n >> 1) : 0x500001 + n;
    return next(0x1000000);
}

static void one(HDC src, HDC dst, DWORD w, DWORD h, DWORD ax, DWORD ay, DWORD kind, DWORD packed, DWORD y, DWORD extra) {
    DWORD *s = NULL, *d = NULL, hash = 0x811C9DC5u, i;
    HBITMAP a = dib((LONG)w, (LONG)h, &s), b = dib((LONG)(w * ax), (LONG)(h * ay), &d);
    HGDIOBJ old_src, old_dst;
    DWORD params[9];
    if (!a || !b) ExitProcess(1);
    old_src = SelectObject(src, a);
    old_dst = SelectObject(dst, b);
    SetStretchBltMode(dst, 4);
    for (i = 0; i < w * h; i++) s[i] = 0;
    s[1] = 0xff;
    s[w] = 0xff00;
    s[w + 1] = 0xff0000;
    for (i = 0; i < packed && 2 + i < w * h; i++) {
        DWORD at = i < w - 2 ? i + 2 : (i + 4 < w * h ? i + 4 : 2);
        s[at] = color(kind, i);
    }
    if (y < h) for (i = 0; i < extra && i + 2 < w; i++) s[w * y + 2 + i] = 0x600001 + i * 4;
    StretchBlt(dst, 0, 0, (int)(w * ax), (int)(h * ay), src, 0, 0, (int)w, (int)h, SRCCOPY);
    GdiFlush();
    for (i = 0; i < w * ax * h * ay; i++) hash = (hash ^ (d[i] & 0xffffff)) * 0x01000193u;
    params[0] = w; params[1] = h; params[2] = ax; params[3] = ay; params[4] = kind; params[5] = packed; params[6] = y; params[7] = extra; params[8] = hash;
    for (i = 0; i < 9; i++) {
        put_hex(params[i]);
        put(i < 8 ? " " : "\r\n");
    }
    SelectObject(src, old_src);
    SelectObject(dst, old_dst);
    DeleteObject(a);
    DeleteObject(b);
}

void entry(void) {
    static const DWORD widths[] = {8, 16, 24, 32, 49, 64, 96, 97, 128, 200, 300, 768};
    static const DWORD scales[][2] = {{2, 2}, {3, 3}, {4, 4}, {2, 4}, {6, 6}, {7, 3}, {8, 8}, {5, 2}};
    HDC src, dst;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    src = CreateCompatibleDC(NULL);
    dst = CreateCompatibleDC(NULL);
    for (i = 0; i < 200; i++) {
        DWORD w = widths[next(12)], r = 2304 / w + 1, h, ax = 2, ay = 2, kind = next(3), l, packed, y, extra, group = i % 5;
        if (group == 4) {
            /* 16384 画素を超える元。 */
            h = 16384 / w + 1 + next(40);
            packed = next(40);
            y = next(h);
            extra = next(24);
        } else {
            h = r + (next(4) == 0 ? 0 : next(48));
            if (w * h > 16384) h = 16384 / w;
            l = w * r / (h == r ? 8 : 16);
            packed = next(2) ? l - 4 + next(9) : next(2 * l + 1);
            y = next(h);
            if (next(2) && h > r) y = h - r + next(8);
            extra = next(6);
            if (next(8) == 0) packed = w * h;
        }
        if (group == 3) {
            DWORD k = next(8);
            ax = scales[k][0];
            ay = scales[k][1];
        }
        one(src, dst, w, h, ax, ay, kind, packed, y, extra);
    }
    ExitProcess(42);
}
