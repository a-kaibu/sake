#define OUT_HELD 32768
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePen(GPOBJ pen);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int unit);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, REAL scale);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipResetWorldTransform(GPOBJ g);
static DWORD pixels[1024];
static GPOBJ g, image;
IMPORT DWORD WINAPI GdipSetWorldTransform(GPOBJ g, GPOBJ m);
IMPORT DWORD WINAPI GdipDeleteMatrix(GPOBJ m);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD c, GPOBJ *b);
IMPORT DWORD WINAPI GdipFillPolygon(GPOBJ g, GPOBJ b, const void *p, int n, int mode);
IMPORT DWORD WINAPI GdipDeleteBrush(GPOBJ b);
static void row(DWORD id, DWORD st) {
    DWORD sum = 2166136261u;
    int i, x, y;
    say("r "); say_hex(id); say(" "); say_hex(st);
    for (i = 0; i < 1024; i++) sum = (sum ^ pixels[i]) * 16777619u;
    say(" "); say_hex(sum);
    for (y = 0; y < 32; y++) { DWORD bits = 0; for (x = 0; x < 32; x++) if (pixels[y * 32 + x] >> 24) bits |= 1u << x; say(" "); say_hex(bits); }
    end_line();
    for (i = 0; i < 1024; i++) pixels[i] = 0;
}
IMPORT DWORD WINAPI GdipFillRectangles(GPOBJ g, GPOBJ b, const DWORD *r, int n);
IMPORT DWORD WINAPI GdipDrawEllipse(GPOBJ g, GPOBJ p, DWORD x, DWORD y, DWORD w, DWORD h);
IMPORT DWORD WINAPI GdipDrawBezier(GPOBJ g, GPOBJ p, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f, DWORD g2, DWORD h);
IMPORT DWORD WINAPI GdipDrawPath(GPOBJ g, GPOBJ p, GPOBJ path);
IMPORT DWORD WINAPI GdipCreatePath(int fill, GPOBJ *path);
IMPORT DWORD WINAPI GdipCreatePath2(const DWORD *pts, const PIXEL_BYTE *types, int count, int fill, GPOBJ *path);
IMPORT DWORD WINAPI GdipAddPathEllipse(GPOBJ path, DWORD x, DWORD y, DWORD w, DWORD h);
IMPORT DWORD WINAPI GdipAddPathRectangle(GPOBJ path, DWORD x, DWORD y, DWORD w, DWORD h);
IMPORT DWORD WINAPI GdipDeletePath(GPOBJ path);
IMPORT DWORD WINAPI GdipCreateMatrix2(DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f, GPOBJ *m);
static const DWORD RS[16][8] = {{0x40c00000, 0x40500000, 0x41140000, 0x41540000, 0x3fe00000, 0x40000000, 0x41800000, 0x41380000},
{0x40200000, 0x40d80000, 0x41440000, 0x40700000, 0x41100000, 0x40880000, 0x40600000, 0x40880000},
{0x40f80000, 0x40f00000, 0x40800000, 0x40d80000, 0x40100000, 0x411c0000, 0x411c0000, 0x40700000},
{0x41200000, 0x40300000, 0x40d00000, 0x41500000, 0x41300000, 0x41240000, 0x40700000, 0x41400000},
{0x41240000, 0x40e80000, 0x40700000, 0x40d00000, 0x3fc00000, 0x411c0000, 0x41840000, 0x40a00000},
{0x40b00000, 0x40f00000, 0x40a80000, 0x41380000, 0x40300000, 0x41200000, 0x40f80000, 0x413c0000},
{0x413c0000, 0x40700000, 0x40900000, 0x41440000, 0x41200000, 0x41300000, 0x40c00000, 0x410c0000},
{0x40200000, 0x411c0000, 0x41640000, 0x40800000, 0x41200000, 0x3fe00000, 0x414c0000, 0x40c80000},
{0x410c0000, 0x413c0000, 0x41380000, 0x411c0000, 0x41540000, 0x40c00000, 0x41240000, 0x41440000},
{0x41040000, 0x40d80000, 0x40f80000, 0x40d80000, 0x41580000, 0x40700000, 0x41600000, 0x41740000},
{0x40980000, 0x40100000, 0x41400000, 0x40f80000, 0x41140000, 0x410c0000, 0x41880000, 0x41040000},
{0x41480000, 0x41000000, 0x40f00000, 0x41480000, 0x40000000, 0x40300000, 0x41300000, 0x41180000},
{0x40600000, 0x41500000, 0x41040000, 0x40a80000, 0x410c0000, 0x40f00000, 0x40600000, 0x41580000},
{0x40000000, 0x41500000, 0x413c0000, 0x41400000, 0x41580000, 0x40c00000, 0x41040000, 0x41600000},
{0x40d00000, 0x41280000, 0x412c0000, 0x41440000, 0x415c0000, 0x41040000, 0x40800000, 0x41820000},
{0x40100000, 0x40a80000, 0x41280000, 0x41600000, 0x41380000, 0x40000000, 0x40700000, 0x41680000}};
IMPORT DWORD WINAPI GdipSetPixelOffsetMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipDrawCurve(GPOBJ g, GPOBJ p, const DWORD *pts, int n);
IMPORT DWORD WINAPI GdipDrawCurve2(GPOBJ g, GPOBJ p, const DWORD *pts, int n, DWORD t);
IMPORT DWORD WINAPI GdipDrawCurve3(GPOBJ g, GPOBJ p, const DWORD *pts, int n, int off, int segs, DWORD t);
IMPORT DWORD WINAPI GdipDrawClosedCurve(GPOBJ g, GPOBJ p, const DWORD *pts, int n);
IMPORT DWORD WINAPI GdipDrawClosedCurve2(GPOBJ g, GPOBJ p, const DWORD *pts, int n, DWORD t);
IMPORT DWORD WINAPI GdipFillClosedCurve(GPOBJ g, GPOBJ b, const DWORD *pts, int n);
IMPORT DWORD WINAPI GdipFillClosedCurve2(GPOBJ g, GPOBJ b, const DWORD *pts, int n, DWORD t, int fill);
IMPORT DWORD WINAPI GdipGetPixelOffsetMode(GPOBJ g, int *mode);
IMPORT DWORD WINAPI GdipDrawLine(GPOBJ g, GPOBJ p, DWORD a, DWORD b, DWORD c, DWORD d);
IMPORT DWORD WINAPI GdipFillRectangle(GPOBJ g, GPOBJ br, DWORD x, DWORD y, DWORD w, DWORD h);
IMPORT DWORD WINAPI GdipFillEllipse(GPOBJ g, GPOBJ br, DWORD x, DWORD y, DWORD w, DWORD h);
IMPORT DWORD WINAPI GdipSetClipRect(GPOBJ g, DWORD x, DWORD y, DWORD w, DWORD h, int mode);
IMPORT DWORD WINAPI GdipResetClip(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawRectangle(GPOBJ g, GPOBJ p, DWORD x, DWORD y, DWORD w, DWORD h);
void entry(void) {
    DWORD token = gp_start();
    static const DWORD M[2][6] = {{0x3f800000, 0, 0, 0x3f800000, 0, 0}, {0x3f5db3d7, 0x3f000000, 0xbf000000, 0x3f5db3d7, 0x41400000, 0x3f800000}};
    static const int N[6] = {1, 2, 3, 4, 6, 0};
    static const DWORD T[2] = {0x3f000000, 0x3fc00000};
    DWORD k, m, t, kind;
    GPOBJ pen = 0, brush = 0, matrix = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(32, 32, 128, 0x26200a, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
    for (k = 0; k < 12; k++) for (t = 0; t < 2; t++) for (m = 0; m < 2; m++) for (kind = 0; kind < 7; kind++) {
        const DWORD *pts = &RS[k][0];
        DWORD st;
        int n = N[k % 6 == 5 ? 5 : k % 6];
        GdipCreatePen1(0xffffffff, 0x3f800000, 0, &pen);
        GdipCreateSolidFill(0xffffffff, &brush);
        GdipCreateMatrix2(M[m][0], M[m][1], M[m][2], M[m][3], M[m][4], M[m][5], &matrix);
        GdipSetWorldTransform(g, matrix);
        GdipSetSmoothingMode(g, t == 0 ? 3 : 4);
        if (n > 6) n = 6;
        if (kind == 0) st = GdipDrawCurve(g, pen, pts, n);
        else if (kind == 1) st = GdipDrawCurve2(g, pen, pts, n, T[k & 1]);
        else if (kind == 2) st = GdipDrawCurve3(g, pen, pts, n, 1, 2, T[k & 1]);
        else if (kind == 3) st = GdipDrawClosedCurve(g, pen, pts, n);
        else if (kind == 4) st = GdipDrawClosedCurve2(g, pen, pts, n, T[k & 1]);
        else if (kind == 5) st = GdipFillClosedCurve(g, brush, pts, n);
        else st = GdipFillClosedCurve2(g, brush, pts, n, T[k & 1], k & 1);
        row(k << 12 | t << 8 | m << 4 | kind, st);
        GdipDeletePen(pen);
        GdipDeleteBrush(brush);
        GdipDeleteMatrix(matrix);
    }
    say("n "); say_hex(GdipDrawCurve(g, 0, &RS[0][0], 4)); say(" "); say_hex(GdipDrawCurve(0, 0, 0, 4)); say(" "); say_hex(GdipFillClosedCurve(g, 0, &RS[0][0], 4)); end_line();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
