/*
 * GDI+ の描く先のワールド変換を確かめる。変換の操作の答えと行列、軸に沿った変換の下の長方形の塗り
 * (塗った画素の列の位置と、滑らかにするときは行ごとの画素の値の和) と、移動の下の線を出す。
 */
#define OUT_HELD 16384
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipCreateMatrix(GPOBJ *m);
IMPORT DWORD WINAPI GdipCreateMatrix2(REAL a, REAL b, REAL c, REAL d, REAL e, REAL f, GPOBJ *m);
IMPORT DWORD WINAPI GdipGetMatrixElements(GPOBJ m, REAL *e);
IMPORT DWORD WINAPI GdipGetWorldTransform(GPOBJ g, GPOBJ m);
IMPORT DWORD WINAPI GdipSetWorldTransform(GPOBJ g, GPOBJ m);
IMPORT DWORD WINAPI GdipMultiplyWorldTransform(GPOBJ g, GPOBJ m, int order);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipRotateWorldTransform(GPOBJ g, REAL a, int order);
IMPORT DWORD WINAPI GdipResetWorldTransform(GPOBJ g);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD c, GPOBJ *b);
IMPORT DWORD WINAPI GdipFillRectangle(GPOBJ g, GPOBJ b, REAL x, REAL y, REAL w, REAL h);
IMPORT DWORD WINAPI GdipCreatePen1(DWORD c, REAL w, int unit, GPOBJ *p);
IMPORT DWORD WINAPI GdipDrawLineI(GPOBJ g, GPOBJ p, int x1, int y1, int x2, int y2);
IMPORT DWORD WINAPI GdipGraphicsClear(GPOBJ g, DWORD c);
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipSaveGraphics(GPOBJ g, DWORD *state);
IMPORT DWORD WINAPI GdipRestoreGraphics(GPOBJ g, DWORD state);
IMPORT DWORD WINAPI GdipBeginContainer2(GPOBJ g, DWORD *state);
IMPORT DWORD WINAPI GdipEndContainer(GPOBJ g, DWORD state);
IMPORT DWORD WINAPI GdipSetCompositingQuality(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetCompositingQuality(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetInterpolationMode(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetTextRenderingHint(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetTextRenderingHint(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetSmoothingMode(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetPageUnit(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, REAL v);
IMPORT DWORD WINAPI GdipGetPageScale(GPOBJ g, REAL *v);
IMPORT DWORD WINAPI GdipSetTextContrast(GPOBJ g, DWORD v);
IMPORT DWORD WINAPI GdipGetTextContrast(GPOBJ g, DWORD *v);
IMPORT DWORD WINAPI GdipSetRenderingOrigin(GPOBJ g, int x, int y);
IMPORT DWORD WINAPI GdipGetRenderingOrigin(GPOBJ g, int *x, int *y);


static GPOBJ g, m, m2, image, brush, pen;
static DWORD pixels[256];
static void num(DWORD v) { say(" "); say_hex(v); }
static void status(const char *tag, DWORD st) { say(tag); say("="); say_status(st); end_line(); }
static void show(const char *tag, DWORD st) {
    REAL e[6] = {0, 0, 0, 0, 0, 0};
    int i;
    GdipGetWorldTransform(g, m);
    GdipGetMatrixElements(m, e);
    say(tag); say(" "); say_status(st);
    for (i = 0; i < 6; i++) num(e[i]);
    end_line();
}
static void wipe(void) { int i; for (i = 0; i < 256; i++) pixels[i] = 0; }
static void mask(const char *tag, DWORD st) {
    int x, y;
    say(tag); say(" "); say_status(st);
    for (y = 0; y < 16; y++) {
        DWORD bits = 0, sum = 0;
        for (x = 0; x < 16; x++) { DWORD p = pixels[y * 16 + x]; if (p) bits |= 1u << x; sum = sum * 31 + p; }
        num(bits);
    }
    end_line();
}
static void values(const char *tag) {
    int y;
    say(tag);
    for (y = 0; y < 16; y++) { DWORD sum = 0; int x; for (x = 0; x < 16; x++) sum = sum * 31 + pixels[y * 16 + x]; num(sum); }
    end_line();
}
static void draws(const char *name, int lines) {
    static const REAL rects[4][4] = {
        {0x40000000, 0x40000000, 0x40800000, 0x40400000}, /* 2 2 4 3 */
        {0x3fc00000, 0x40200000, 0x40a00000, 0x40b00000}, /* 1.5 2.5 5 5.5 */
        {0x00000000, 0x00000000, 0x41000000, 0x41000000}, /* 0 0 8 8 */
        {0x40c00000, 0x40c00000, 0xc0400000, 0x40000000}, /* 6 6 -3 2 */
    };
    int i, smooth;
    for (smooth = 3; smooth <= 4; smooth++) {
        GdipSetSmoothingMode(g, smooth);
        for (i = 0; i < 4; i++) {
            DWORD st;
            wipe();
            st = GdipFillRectangle(g, brush, rects[i][0], rects[i][1], rects[i][2], rects[i][3]);
            mask(name, st);
            if (smooth == 4) values(name);
        }
        if (!lines) continue;
        wipe();
        mask(name, GdipDrawLineI(g, pen, 1, 2, 9, 7));
    }
}
void entry(void) {
    DWORD token = gp_start();
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(16, 16, 64, 0x26200a, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipCreateMatrix(&m);
    GdipCreateSolidFill(0xffffffff, &brush);
    GdipCreatePen1(0xffffffff, 0x3f800000, 0, &pen);
    GdipSetPageUnit(g, 2);
    status("null-t", GdipTranslateWorldTransform(NULL, 0, 0, 0));
    show("t-bad-order", GdipTranslateWorldTransform(g, 0x3f800000, 0x3f800000, 2));
    show("t-pre", GdipTranslateWorldTransform(g, 0x3f800000, 0x40000000, 0));
    show("s-pre", GdipScaleWorldTransform(g, 0x40000000, 0x40400000, 0));
    show("s-app", GdipScaleWorldTransform(g, 0x40000000, 0x40400000, 1));
    show("r-pre", GdipRotateWorldTransform(g, 0x41f00000, 0));
    show("r-app", GdipRotateWorldTransform(g, 0x42340000, 1));
    show("s-zero", GdipScaleWorldTransform(g, 0, 0x3f800000, 0));
    show("t-nan", GdipTranslateWorldTransform(g, 0x7fc00000, 0, 0));
    show("reset", GdipResetWorldTransform(g));
    GdipCreateMatrix2(0x3f800000, 0x40000000, 0x40400000, 0x40800000, 0x40a00000, 0x40c00000, &m2);
    show("set", GdipSetWorldTransform(g, m2));
    show("mul-pre", GdipMultiplyWorldTransform(g, m2, 0));
    show("mul-app", GdipMultiplyWorldTransform(g, m2, 1));
    status("set-null", GdipSetWorldTransform(g, NULL));
    status("get-null", GdipGetWorldTransform(g, NULL));
    status("mul-null", GdipMultiplyWorldTransform(g, NULL, 0));
    GdipCreateMatrix2(0, 0, 0, 0, 0, 0, &m2);
    show("set-zero", GdipSetWorldTransform(g, m2));
    show("mul-zero", GdipMultiplyWorldTransform(g, m2, 0));
    GdipCreateMatrix2(0x38d1b717, 0, 0, 0x38d1b717, 0, 0, &m2);
    show("set-tiny", GdipSetWorldTransform(g, m2));
    GdipCreateMatrix2(0x3f800000, 0x3f800000, 0x3f800000, 0x3f800000, 0, 0, &m2);
    show("set-singular", GdipSetWorldTransform(g, m2));
    GdipCreateMatrix2(0x7f800000, 0, 0, 0x3f800000, 0, 0, &m2);
    show("set-inf", GdipSetWorldTransform(g, m2));
    GdipCreateMatrix2(0x3f800000, 0, 0, 0x3f800000, 0x7f800000, 0, &m2);
    show("set-inf-move", GdipSetWorldTransform(g, m2));
    GdipResetWorldTransform(g);
    show("s-tiny", GdipScaleWorldTransform(g, 0x1e3ce508, 0x1e3ce508, 0));
    GdipResetWorldTransform(g);
    {
        DWORD a = 0;
        show("saved", GdipSaveGraphics(g, &a));
        show("save-moved", GdipTranslateWorldTransform(g, 0x40400000, 0x40800000, 0));
        show("restored", GdipRestoreGraphics(g, a));
        show("save-moved", GdipTranslateWorldTransform(g, 0x40400000, 0x40800000, 0));
        show("contained", GdipBeginContainer2(g, &a));
        show("in-moved", GdipTranslateWorldTransform(g, 0x3f800000, 0x3f800000, 0));
        show("ended", GdipEndContainer(g, a));
    }
    GdipResetWorldTransform(g);

    draws("id", 1);
    GdipTranslateWorldTransform(g, 0x3fc00000, 0x40200000, 0);
    draws("tr", 1);
    GdipResetWorldTransform(g);
    GdipScaleWorldTransform(g, 0x3fc00000, 0x3f400000, 0);
    draws("sc", 0);
    GdipTranslateWorldTransform(g, 0x3e99999a, 0x3f333333, 0);
    draws("sctr", 0);
    GdipResetWorldTransform(g);
    GdipTranslateWorldTransform(g, 0x41000000, 0x41000000, 0);
    GdipScaleWorldTransform(g, 0xbf800000, 0x3f800000, 0);
    draws("flip", 0);
    GdipResetWorldTransform(g);
    GdipSetPageScale(g, 0x40000000);
    GdipTranslateWorldTransform(g, 0x3fa00000, 0x3fa00000, 0);
    draws("page2", 0);
    GdipDeleteGraphics(g);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
