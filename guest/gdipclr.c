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
static const DWORD BACK[4] = {0xc0880000, 0x41200000, 0x42200000, 0x40c80000};
static const DWORD EMPTY[4] = {0x40800000, 0x40800000, 0, 0x40800000};
IMPORT DWORD WINAPI GdipCreateRegionRect(const DWORD *r, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateRegion(GPOBJ *made);
IMPORT DWORD WINAPI GdipSetClipRegion(GPOBJ g, GPOBJ r, int mode);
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
IMPORT DWORD WINAPI GdipFillPath(GPOBJ g, GPOBJ b, GPOBJ p);
IMPORT DWORD WINAPI GdipSetClipPath(GPOBJ g, GPOBJ p, int mode);
IMPORT DWORD WINAPI GdipResetClip(GPOBJ g);
IMPORT DWORD WINAPI GdipFillRegion(GPOBJ g, GPOBJ b, GPOBJ r);
IMPORT DWORD WINAPI GdipDeleteRegion(GPOBJ r);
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
IMPORT DWORD WINAPI GdipAddPathCurve2(GPOBJ path, const DWORD *pts, int n, DWORD tension);
IMPORT DWORD WINAPI GdipAddPathPolygon(GPOBJ path, const DWORD *pts, int n);
IMPORT DWORD WINAPI GdipSetClipRect(GPOBJ g, DWORD x, DWORD y, DWORD w, DWORD h, int mode);
IMPORT DWORD WINAPI GdipGetClipBounds(GPOBJ g, DWORD *r);
void entry(void) {
    DWORD token = gp_start();
    static const DWORD S[3][6] = {{0x3f800000, 0, 0, 0x3f800000, 0, 0}, {0x3fc00000, 0, 0, 0x3fc00000, 0x3e800000, 0x3f000000}, {0x3f400000, 0, 0, 0x3fa00000, 0x40200000, 0x3fc00000}};
    static const DWORD ALL[4] = {0xc2c80000, 0xc2c80000, 0x43480000, 0x43480000};
    static const DWORD R[4] = {0x40c00000, 0x40a00000, 0x41800000, 0x41700000};
    DWORD k, m, shape, mode, t;
    GPOBJ brush = 0, matrix = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(32, 32, 128, 0x26200a, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
    for (k = 0; k < 16; k++) for (m = 0; m < 3; m++) for (shape = 0; shape < 5; shape++) {
        DWORD st, st2, b[4];
        GPOBJ region = 0;
        mode = (k + shape) % 6;
        t = k & 1;
        GdipCreateSolidFill(0xffffffff, &brush);
        GdipCreateMatrix2(S[m][0], S[m][1], S[m][2], S[m][3], S[m][4], S[m][5], &matrix);
        GdipSetWorldTransform(g, matrix);
        GdipSetSmoothingMode(g, t ? 4 : 3);
        if (shape == 0) GdipCreateRegionRect(RS[k], &region);
        else if (shape == 1) GdipCreateRegion(&region);
        else if (shape == 2) GdipCreateRegionRect(EMPTY, &region);
        else if (shape == 3) GdipCreateRegionRect(BACK, &region);
        else GdipCreateRegionRect(RS[(k + 5) & 15], &region);
        GdipSetClipRect(g, R[0], R[1], R[2], R[3], 0);
        st = GdipSetClipRegion(g, region, (int)mode);
        st2 = GdipGetClipBounds(g, b);
        say("b "); say_hex(k << 12 | m << 8 | shape); say(" "); say_hex(st); say(" "); say_hex(st2);
        if (!st2) { say(" "); say_hex(b[0]); say(" "); say_hex(b[1]); say(" "); say_hex(b[2]); say(" "); say_hex(b[3]); }
        end_line();
        GdipResetWorldTransform(g);
        st = GdipFillRectangle(g, brush, ALL[0], ALL[1], ALL[2], ALL[3]);
        GdipResetClip(g);
        row(k << 12 | m << 8 | shape, st);
        GdipDeleteRegion(region);
        GdipDeleteBrush(brush);
        GdipDeleteMatrix(matrix);
    }
    say("n "); say_hex(GdipSetClipRegion(g, 0, 0)); say(" "); say_hex(GdipSetClipRegion(0, 0, 0));
    { GPOBJ region = 0; GdipCreateRegion(&region); say(" "); say_hex(GdipSetClipRegion(g, region, 6)); say(" "); say_hex(GdipSetClipRegion(g, region, 0)); GdipDeleteRegion(region); }
    end_line();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
