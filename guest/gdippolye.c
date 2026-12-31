#define OUT_HELD 32768
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePen(GPOBJ pen);
IMPORT DWORD WINAPI GdipDrawLineI(GPOBJ g, GPOBJ pen, int x0, int y0, int x1, int y1);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int unit);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, DWORD scale);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipResetWorldTransform(GPOBJ g);
static DWORD pixels[1024];
static GPOBJ g, image;
IMPORT DWORD WINAPI GdipCreateMatrix2(DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetWorldTransform(GPOBJ g, GPOBJ m);
IMPORT DWORD WINAPI GdipDeleteMatrix(GPOBJ m);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD c, GPOBJ *b);
IMPORT DWORD WINAPI GdipFillPolygon(GPOBJ g, GPOBJ b, const void *p, int n, int mode);
IMPORT DWORD WINAPI GdipDeleteBrush(GPOBJ b);
IMPORT DWORD WINAPI GdipFillPolygonI(GPOBJ g, GPOBJ b, const void *p, int n, int mode);
IMPORT DWORD WINAPI GdipFillPolygon2(GPOBJ g, GPOBJ b, const void *p, int n);
IMPORT DWORD WINAPI GdipFillPolygon2I(GPOBJ g, GPOBJ b, const void *p, int n);
IMPORT DWORD WINAPI GdipSetWorldTransform(GPOBJ g, GPOBJ m);
IMPORT DWORD WINAPI GdipCreateMatrix2(DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f, GPOBJ *made);
static void tell(const char *name, DWORD st) {
    DWORD sum = 2166136261u;
    int i;
    for (i = 0; i < 1024; i++) sum = (sum ^ pixels[i]) * 16777619u;
    say(name); say(" "); say_hex(st); say(" "); say_hex(sum); end_line(); gp_flush();
    for (i = 0; i < 1024; i++) pixels[i] = 0;
}
IMPORT DWORD WINAPI GdipCreateLineBrushI(const int *a, const int *b, DWORD c1, DWORD c2, int wrap, GPOBJ *made);
void entry(void) {
    DWORD token = gp_start();
    static const int P[14] = {2, 3, 25, 6, 14, 28, 4, 20, 20, 2, 27, 27, 1, 1};
    static const DWORD F[6] = {0x40000000, 0x40400000, 0x41c80000, 0x40c00000, 0x41600000, 0x41e00000};
    static const char *NAMES[] = {"n0", "n1", "n2", "n3", "n4", "n6", "neg", "mode2", "mode9", "nobrush", "nopoints", "nog"};
    static const int COUNT[] = {0, 1, 2, 3, 4, 6, -1, 3, 3, 3, 3, 3};
    static const int MODE[] = {0, 0, 0, 0, 1, 0, 0, 2, 9, 0, 0, 0};
    GPOBJ brush = 0, matrix = 0;
    int k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(32, 32, 128, 0x26200a, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipCreateSolidFill(0x80ff8040, &brush);
    for (k = 0; k < 12; k++) {
        GPOBJ bb = k == 9 ? 0 : brush, gg = k == 11 ? 0 : g;
        const int *pp = k == 10 ? 0 : P;
        if (k == 10) {
            tell(NAMES[k], GdipFillPolygon(gg, bb, 0, COUNT[k], MODE[k]));
            tell(NAMES[k], GdipFillPolygon2(gg, bb, 0, COUNT[k]));
            continue;
        }
        tell(NAMES[k], GdipFillPolygonI(gg, bb, pp, COUNT[k], MODE[k]));
        tell(NAMES[k], GdipFillPolygon2I(gg, bb, pp, COUNT[k]));
    }
    tell("float", GdipFillPolygon2(g, brush, F, 3));
    GdipSetSmoothingMode(g, 4);
    GdipCreateMatrix2(0x3f5db3d7, 0x3f000000, 0xbf000000, 0x3f5db3d7, 0x41400000, 0x3f800000, &matrix);
    GdipSetWorldTransform(g, matrix);
    tell("rot", GdipFillPolygonI(g, brush, P, 5, 0));
    tell("rot2", GdipFillPolygonI(g, brush, P, 5, 1));
    GdipCreateMatrix2(0x40000000, 0, 0x3f000000, 0x3f400000, 0x3e800000, 0x40a00000, &matrix);
    GdipSetWorldTransform(g, matrix);
    tell("shear", GdipFillPolygon(g, brush, F, 3, 0));
    GdipSetPageUnit(g, 2);
    GdipSetPageScale(g, 0x3fc00000);
    tell("scale", GdipFillPolygonI(g, brush, P, 4, 0));
    {
        static const int A[2] = {0, 0}, B[2] = {20, 10};
        GPOBJ ramp = 0;
        int m;
        GdipCreateLineBrushI(A, B, 0xffff0000, 0x400000ff, 0, &ramp);
        GdipSetPageScale(g, 0x3f800000);
        GdipCreateMatrix2(0x3f800000, 0, 0, 0x3f800000, 0, 0, &matrix);
        GdipSetWorldTransform(g, matrix);
        for (m = 3; m < 5; m++) {
            GdipSetSmoothingMode(g, m);
            tell("ramp", GdipFillPolygonI(g, ramp, P, 6, 1));
        }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
