/*
 * GdipGetVisibleClipBounds と GdipIsVisibleClipEmpty を、DC とウィンドウの描く先で出す。描く先 6 通り
 * (DIB か DDB を選んだメモリ DC、見せたウィンドウと隠したウィンドウを GdipCreateFromHWND と GetDC で)、
 * DC の切り抜き 5 通り (2 は描く先を作った後に選ぶ)、描く先の切り抜きと変換の 9 通り。
 */
#include "gdiplus.h"
IMPORT DWORD WINAPI GdipCreateFromHDC(void *dc, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateFromHWND(void *window, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipSetClipRect(GPOBJ g, REAL x, REAL y, REAL w, REAL h, int mode);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int unit);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, REAL scale);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipGetVisibleClipBounds(GPOBJ g, REAL *rect);
IMPORT DWORD WINAPI GdipIsVisibleClipEmpty(GPOBJ g, int *empty);
IMPORT DWORD WINAPI GdipGetClipBounds(GPOBJ g, REAL *rect);
IMPORT void *WINAPI CreateCompatibleDC(void *dc);
IMPORT void *WINAPI CreateCompatibleBitmap(void *dc, int width, int height);
IMPORT void *WINAPI CreateDIBSection(void *dc, const void *info, DWORD usage, void **bits, void *section, DWORD offset);
IMPORT void *WINAPI SelectObject(void *dc, void *object);
IMPORT void *WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT int WINAPI CombineRgn(void *to, void *a, void *b, int how);
IMPORT int WINAPI SelectClipRgn(void *dc, void *region);
IMPORT void *WINAPI GetDC(void *window);
IMPORT int WINAPI ReleaseDC(void *window, void *dc);
IMPORT void *WINAPI CreateWindowExA(DWORD ex, const char *cls, const char *name, DWORD style, int x, int y, int w, int h, void *parent, void *menu, void *instance, void *param);
IMPORT DWORD WINAPI RegisterClassA(const void *wc);
IMPORT int WINAPI ShowWindow(void *window, int how);
IMPORT int WINAPI DefWindowProcA(void *window, DWORD msg, DWORD wp, DWORD lp);

static void rect_of(GPOBJ g, int visible) {
    DWORD r[4] = {0x11111111, 0x11111111, 0x11111111, 0x11111111};
    DWORD st = visible ? GdipGetVisibleClipBounds(g, (REAL *)r) : GdipGetClipBounds(g, (REAL *)r);
    int i;
    say(" "); say_status(st);
    for (i = 0; i < 4; i++) { say(" "); say_hex(r[i]); }
}

static void set(GPOBJ g, int s) {
    if (s == 1) GdipSetClipRect(g, 0x40533333, 0x40266666, 0x41233333, 0x40f66666, 0);
    if (s == 2) GdipSetClipRect(g, 0x43480000, 0x43480000, 0x40a00000, 0x40a00000, 0);
    if (s == 3) GdipSetPageUnit(g, 4);
    if (s == 4) { GdipSetPageUnit(g, 2); GdipSetPageScale(g, 0x40400000); }
    if (s == 5) GdipTranslateWorldTransform(g, 0x40100000, 0x3fc00000, 0);
    if (s == 6) GdipScaleWorldTransform(g, 0x40000000, 0x40800000, 0);
    if (s == 7) { GdipSetPageUnit(g, 2); GdipSetPageScale(g, 0x3f333333); GdipSetClipRect(g, 0xc0400000, 0x40b00000, 0x447a0000, 0x40e00000, 0); }
    if (s == 8) { GdipSetPageUnit(g, 6); }
}

static void *clip_of(int d) {
    if (d == 1 || d == 2) return CreateRectRgn(5, 4, 30, 20);
    if (d == 3) {
        void *a = CreateRectRgn(2, 3, 10, 9), *b = CreateRectRgn(20, 15, 33, 26);
        CombineRgn(a, a, b, 2);
        return a;
    }
    return CreateRectRgn(0, 0, 0, 0);
}

void entry(void) {
    static DWORD wc[10];
    static DWORD info[11];
    DWORD token; int t, d, s;
    void *screen, *memory, *ddb, *shown, *hidden, *bits, *dib;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    screen = GetDC(0);
    memory = CreateCompatibleDC(screen);
    info[0] = 40; info[1] = 64; info[2] = 48; info[3] = 1 | 32 << 16;
    dib = CreateDIBSection(0, info, 0, &bits, 0, 0);
    ddb = CreateCompatibleBitmap(screen, 37, 29);
    wc[1] = (DWORD)DefWindowProcA;
    wc[9] = (DWORD)"probe";
    RegisterClassA(wc);
    shown = CreateWindowExA(0, "probe", "probe", 0x80000000u, 10, 10, 100, 80, 0, 0, 0, 0);
    ShowWindow(shown, 5);
    hidden = CreateWindowExA(0, "probe", "probe", 0x80000000u, 10, 10, 90, 70, 0, 0, 0, 0);
    /* 実数の引数は単精度のビット。t: 0 DIB, 1 DDB, 2 shown window, 3 hidden window, 4 shown window DC, 5 hidden window DC */
    for (t = 0; t < 6; t++) for (d = 0; d < 5; d++) for (s = 0; s < 9; s++) {
        GPOBJ g = 0;
        DWORD st = 0;
        void *dc = 0, *window = t == 2 || t == 4 ? shown : hidden, *region = 0;
        int empty = 77;
        if ((t == 2 || t == 3) && d != 0) continue;
        if (t < 2) { dc = memory; SelectObject(dc, t ? ddb : dib); }
        if (t > 3) dc = GetDC(window);
        if (dc) SelectClipRgn(dc, 0);
        if (d && d != 2) { region = clip_of(d); SelectClipRgn(dc, region); }
        st = dc ? GdipCreateFromHDC(dc, &g) : GdipCreateFromHWND(window, &g);
        if (d == 2) { region = clip_of(d); SelectClipRgn(dc, region); }
        set(g, s);
        say("v "); say_hex(t << 8 | d << 4 | s); say(" "); say_status(st);
        rect_of(g, 1);
        st = GdipIsVisibleClipEmpty(g, &empty);
        say(" "); say_status(st); say(" "); say_hex(empty);
        rect_of(g, 0);
        end_line();
        GdipDeleteGraphics(g);
        if (dc) SelectClipRgn(dc, 0);
        if (t > 3) ReleaseDC(window, dc);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
