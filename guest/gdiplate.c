/*
 * メモリ DC の GDI+ の描く先は、作ったときの DC の切り抜きを使う。作る前と作った後の切り抜き
 * (無し、四角二つ、空) の組で、塗り二つと GdipGraphicsClear の画素と、見える範囲を出す。
 */
#include "gdiplus.h"
IMPORT DWORD WINAPI GdipCreateFromHDC(void *dc, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *brush);
IMPORT DWORD WINAPI GdipFillRectangleI(GPOBJ g, GPOBJ brush, int x, int y, int w, int h);
IMPORT DWORD WINAPI GdipGraphicsClear(GPOBJ g, DWORD color);
IMPORT DWORD WINAPI GdipGetVisibleClipBounds(GPOBJ g, REAL *rect);
IMPORT void *WINAPI CreateCompatibleDC(void *dc);
IMPORT void *WINAPI CreateDIBSection(void *dc, const void *info, DWORD usage, void **bits, void *section, DWORD offset);
IMPORT void *WINAPI SelectObject(void *dc, void *object);
IMPORT void *WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT int WINAPI SelectClipRgn(void *dc, void *region);

/* 塗られた画素を囲む四角と数を出す */
static void changed(const DWORD *px) {
    int x, y, l = 99, t = 99, r = 0, b = 0, n = 0;
    for (y = 0; y < 48; y++) for (x = 0; x < 64; x++) if (px[y * 64 + x]) {
        n++;
        if (x < l) l = x;
        if (y < t) t = y;
        if (x >= r) r = x + 1;
        if (y >= b) b = y + 1;
    }
    say(" "); say_hex(n); say(" "); say_hex(l); say(" "); say_hex(t); say(" "); say_hex(r); say(" "); say_hex(b);
}

void entry(void) {
    static DWORD info[11];
    DWORD token; int c, k, i;
    void *dc, *bits, *dib;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    dc = CreateCompatibleDC(0);
    info[0] = 40; info[1] = 64; info[2] = (DWORD)-48; info[3] = 1 | 32 << 16;
    dib = CreateDIBSection(0, info, 0, &bits, 0, 0);
    SelectObject(dc, dib);
    /* c: 作る前の切り抜き -> 作った後の切り抜き。0 は無し、1 と 2 は違う四角、3 は空 */
    for (c = 0; c < 16; c++) for (k = 0; k < 3; k++) {
        static const int R[4][4] = {{0, 0, 0, 0}, {5, 4, 30, 20}, {20, 10, 50, 40}, {0, 0, 0, 0}};
        int before = c >> 2, after = c & 3;
        GPOBJ g = 0, brush = 0;
        DWORD st, st2 = 0;
        for (i = 0; i < 64 * 48; i++) ((DWORD *)bits)[i] = 0;
        SelectClipRgn(dc, before ? CreateRectRgn(R[before][0], R[before][1], R[before][2], R[before][3]) : 0);
        st = GdipCreateFromHDC(dc, &g);
        SelectClipRgn(dc, after ? CreateRectRgn(R[after][0], R[after][1], R[after][2], R[after][3]) : 0);
        GdipCreateSolidFill(0x80ff0000, &brush);
        if (k == 0) st2 = GdipFillRectangleI(g, brush, 0, 0, 64, 48);
        if (k == 1) { GdipCreateSolidFill(0xff00ff00, &brush); st2 = GdipFillRectangleI(g, brush, 0, 0, 64, 48); }
        if (k == 2) st2 = GdipGraphicsClear(g, 0xff0000ff);
        say("l "); say_hex(c << 4 | k); say(" "); say_status(st); say(" "); say_status(st2);
        changed((const DWORD *)bits);
        {
            DWORD r[4];
            st = GdipGetVisibleClipBounds(g, (REAL *)r);
            say(" "); say_status(st);
            for (i = 0; i < 4; i++) { say(" "); say_hex(r[i]); }
        }
        end_line();
        GdipDeleteGraphics(g);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
