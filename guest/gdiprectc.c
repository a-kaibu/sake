/*
 * GDI+ の長方形版の入れ物 (GdipBeginContainer, GdipBeginContainerI) を確かめる。長方形の対応、単位、外の変換と単位、
 * 入れ物の中の変換と単位と入れ子ごとに、読める変換、切り抜きの範囲、塗った画素を出す。
 */
#define OUT_HELD 32768
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *made);
IMPORT DWORD WINAPI GdipFillRectangleI(GPOBJ g, GPOBJ brush, int x, int y, int w, int h);
IMPORT DWORD WINAPI GdipBeginContainer(GPOBJ g, const REAL *dst, const REAL *src, int unit, DWORD *state);
IMPORT DWORD WINAPI GdipBeginContainerI(GPOBJ g, const int *dst, const int *src, int unit, DWORD *state);
IMPORT DWORD WINAPI GdipBeginContainer2(GPOBJ g, DWORD *state);
IMPORT DWORD WINAPI GdipEndContainer(GPOBJ g, DWORD state);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipResetWorldTransform(GPOBJ g);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, REAL v);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetPageScale(GPOBJ g, REAL *v);
IMPORT DWORD WINAPI GdipGetPageUnit(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipGetClipBounds(GPOBJ g, REAL *r);
IMPORT DWORD WINAPI GdipGetVisibleClipBounds(GPOBJ g, REAL *r);
IMPORT DWORD WINAPI GdipCreateMatrix(GPOBJ *m);
IMPORT DWORD WINAPI GdipGetWorldTransform(GPOBJ g, GPOBJ m);
IMPORT DWORD WINAPI GdipGetMatrixElements(GPOBJ m, REAL *e);
static DWORD pixels[256];
static GPOBJ g, image, brush, matrix;
static void num(DWORD v) { say(" "); say_hex(v); }
static void look(void) {
    REAL e[6], r[4] = {0, 0, 0, 0}, s = 0;
    int unit = 0, i, x, y;
    GdipGetWorldTransform(g, matrix); GdipGetMatrixElements(matrix, e); say(" w"); for (i = 0; i < 6; i++) num(e[i]);
    GdipGetPageUnit(g, &unit); GdipGetPageScale(g, &s); say(" p"); num((DWORD)unit); num(s);
    GdipGetClipBounds(g, r); say(" c"); for (i = 0; i < 4; i++) num(r[i]);
    GdipGetVisibleClipBounds(g, r); say(" v"); for (i = 0; i < 4; i++) num(r[i]);
    for (i = 0; i < 256; i++) pixels[i] = 0;
    say(" f "); say_status(GdipFillRectangleI(g, brush, 1, 1, 2, 2));
    for (y = 0; y < 16; y++) { DWORD bits = 0; for (x = 0; x < 16; x++) if (pixels[y * 16 + x]) bits |= 1u << x; num(bits); }
}
static void box(const char *tag, const REAL *dst, const REAL *src, int unit) {
    DWORD s = 0x55;
    say(tag); say(" "); say_status(GdipBeginContainer(g, dst, src, unit, &s)); num((DWORD)(s != 0x55)); look(); end_line();
    GdipEndContainer(g, s);
}
#define F1 0x3f800000
#define F2 0x40000000
#define F3 0x40400000
#define F4 0x40800000
#define F8 0x41000000
void entry(void) {
    DWORD token = gp_start();
    static const REAL D[4] = {F2, F3, F8, F4}, S[4] = {0, 0, F4, F2}, S1[4] = {F1, F1, F4, F2}, Z[4] = {0, 0, 0, F2}, N[4] = {0, 0, 0xc0800000, F2}, DN[4] = {F8, F8, 0xc0800000, 0xc0800000}, U[4] = {0, 0, F1, F1};
    int u;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(16, 16, 64, 0x26200a, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipCreateSolidFill(0xffffffff, &brush);
    GdipCreateMatrix(&matrix);
    box("map", D, S, 2);
    box("offset", D, S1, 2);
    box("zero-src", D, Z, 2);
    box("neg-src", D, N, 2);
    box("neg-dst", DN, S, 2);
    for (u = 0; u <= 7; u++) { say("unit"); num((DWORD)u); box("", D, U, u); }
    box("null-dst", 0, S, 2);
    box("null-src", D, 0, 2);
    say("null-state "); say_status(GdipBeginContainer(g, D, S, 2, 0)); end_line();
    say("null-g "); say_status(GdipBeginContainer(0, D, S, 2, &token)); end_line();
    GdipTranslateWorldTransform(g, F1, F2, 0);
    box("outer-t", D, S, 2);
    GdipScaleWorldTransform(g, F2, F2, 0);
    box("outer-ts", D, S, 2);
    GdipResetWorldTransform(g);
    GdipSetPageUnit(g, 6);
    GdipSetPageScale(g, F2);
    box("outer-mm", D, S, 2);
    GdipSetPageUnit(g, 4);
    GdipSetPageScale(g, F1);
    box("outer-in", D, U, 2);
    GdipSetPageUnit(g, 2);
    {
        static const int DI[4] = {2, 3, 8, 4}, SI[4] = {-1, 0, 4, 2};
        DWORD a = 0, b = 0;
        say("ints "); say_status(GdipBeginContainerI(g, DI, SI, 2, &a)); look(); end_line();
        GdipTranslateWorldTransform(g, F1, 0, 0);
        say("in-moved"); look(); end_line();
        GdipBeginContainer2(g, &b); say("in-nested"); look(); end_line(); GdipEndContainer(g, b);
        box("in-rect", D, S, 2);
        GdipSetPageUnit(g, 6);
        say("in-mm"); look(); end_line();
        GdipEndContainer(g, a);
        say("after"); look(); end_line();
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
