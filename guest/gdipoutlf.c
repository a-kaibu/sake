#define OUT_HELD 32768
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePen(GPOBJ pen);
IMPORT DWORD WINAPI GdipDrawLineI(GPOBJ g, GPOBJ pen, int x0, int y0, int x1, int y1);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int unit);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, REAL scale);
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
IMPORT DWORD WINAPI GdipDrawPolygon(GPOBJ g, GPOBJ p, const void *pts, int n);
IMPORT DWORD WINAPI GdipDrawLines(GPOBJ g, GPOBJ p, const void *pts, int n);
IMPORT DWORD WINAPI GdipDrawRectangle(GPOBJ g, GPOBJ p, DWORD x, DWORD y, DWORD w, DWORD h);
IMPORT DWORD WINAPI GdipDrawRectangles(GPOBJ g, GPOBJ p, const void *r, int n);
IMPORT DWORD WINAPI GdipDrawLine(GPOBJ g, GPOBJ p, DWORD a, DWORD b, DWORD c, DWORD d);
IMPORT DWORD WINAPI GdipDrawPolygonI(GPOBJ g, GPOBJ p, const int *pts, int n);
IMPORT DWORD WINAPI GdipDrawLinesI(GPOBJ g, GPOBJ p, const int *pts, int n);
IMPORT DWORD WINAPI GdipDrawRectangleI(GPOBJ g, GPOBJ p, int x, int y, int w, int h);
static const DWORD PTS[30][10] = {{0x41240000, 0x41b60000, 0x41b60000, 0x40d80000, 0x41ae0000, 0x41040000, 0x41b20000, 0x40b00000, 0x41000000, 0x41ac0000}, {0x40d80000, 0x40a00000, 0x40500000, 0x41900000, 0x40f80000, 0x41c60000, 0x41240000, 0x3fe00000, 0x416c0000, 0x40a00000}, {0x41a20000, 0x3fa00000, 0x411c0000, 0x40b00000, 0x40600000, 0x41140000, 0x41740000, 0x41c60000, 0x416c0000, 0x40a80000}, {0x41440000, 0x41040000, 0x41840000, 0x41c80000, 0x41940000, 0x41980000, 0x41680000, 0x41b20000, 0x41480000, 0x416c0000}, {0x41300000, 0x41ae0000, 0x40980000, 0x41400000, 0x41a00000, 0x41aa0000, 0x41140000, 0x41b80000, 0x41740000, 0x41940000}, {0x41c60000, 0x40a80000, 0x41700000, 0x41b40000, 0x41c20000, 0x41700000, 0x41900000, 0x40d00000, 0x41240000, 0x40e80000}, {0x418c0000, 0x41440000, 0x41100000, 0x414c0000, 0x41780000, 0x41140000, 0x41a20000, 0x411c0000, 0x41580000, 0x40a00000}, {0x41840000, 0x41940000, 0x41080000, 0x41980000, 0x41080000, 0x40e00000, 0x41ba0000, 0x41480000, 0x40a00000, 0x40500000}, {0x41ae0000, 0x41a80000, 0x417c0000, 0x41540000, 0x3f800000, 0x41c00000, 0x41680000, 0x40100000, 0x41000000, 0x40b00000}, {0x41ba0000, 0x41700000, 0x41aa0000, 0x41100000, 0x40c00000, 0x41c20000, 0x41600000, 0x41c40000, 0x41100000, 0x41ca0000}, {0x40e80000, 0x41bc0000, 0x41a80000, 0x414c0000, 0x418c0000, 0x41be0000, 0x41b00000, 0x40a80000, 0x41bc0000, 0x41a20000}, {0x41c00000, 0x41860000, 0x40f80000, 0x41a60000, 0x40100000, 0x419c0000, 0x41ba0000, 0x419e0000, 0x40000000, 0x41440000}, {0x41c20000, 0x41980000, 0x413c0000, 0x40d80000, 0x41240000, 0x40e00000, 0x40c80000, 0x41d00000, 0x41b60000, 0x41960000}, {0x41000000, 0x40c80000, 0x40400000, 0x41680000, 0x41ac0000, 0x41a00000, 0x41960000, 0x41920000, 0x41b80000, 0x40000000}, {0x413c0000, 0x41ac0000, 0x40700000, 0x418e0000, 0x3f800000, 0x40a00000, 0x412c0000, 0x40980000, 0x41600000, 0x41280000}, {0x41980000, 0x41a00000, 0x41ba0000, 0x40500000, 0x41800000, 0x418c0000, 0x41480000, 0x40000000, 0x3f800000, 0x41300000}, {0x40b80000, 0x41860000, 0x41960000, 0x41900000, 0x418c0000, 0x41800000, 0x41000000, 0x41b20000, 0x40f00000, 0x41240000}, {0x41500000, 0x41880000, 0x41be0000, 0x40c00000, 0x41c40000, 0x40b00000, 0x41140000, 0x41680000, 0x41b60000, 0x40f80000}, {0x41680000, 0x419e0000, 0x41080000, 0x41440000, 0x41cc0000, 0x410c0000, 0x419e0000, 0x41200000, 0x41680000, 0x40f00000}, {0x41400000, 0x41680000, 0x40000000, 0x41300000, 0x41580000, 0x41780000, 0x40700000, 0x40400000, 0x41ca0000, 0x40100000}, {0x3f900000, 0x41af0000, 0x41ce0000, 0x412c0000, 0x40e20000, 0x41760000, 0x41830000, 0x41958000, 0x41570000, 0x413a0000}, {0x41240000, 0x418f0000, 0x416e0000, 0x40ac0000, 0x40b60000, 0x40280000, 0x40920000, 0x414c0000, 0x40c00000, 0x40fe0000}, {0x412b0000, 0x41a20000, 0x41560000, 0x41240000, 0x40040000, 0x41410000, 0x40a20000, 0x40860000, 0x41480000, 0x41858000}, {0x419d8000, 0x419d0000, 0x416e0000, 0x40180000, 0x41430000, 0x41908000, 0x41270000, 0x40a40000, 0x40240000, 0x41350000}, {0x41938000, 0x41c50000, 0x40a00000, 0x3f900000, 0x410f0000, 0x41b60000, 0x40b80000, 0x40740000, 0x41828000, 0x414e0000}, {0x41400000, 0x41170000, 0x40fa0000, 0x40200000, 0x41bf8000, 0x41090000, 0x41b28000, 0x410a0000, 0x418d0000, 0x41cb0000}, {0x40e60000, 0x419a8000, 0x41590000, 0x41a68000, 0x402c0000, 0x41940000, 0x40280000, 0x40960000, 0x41a50000, 0x40ac0000}, {0x41ca8000, 0x414d0000, 0x41908000, 0x415b0000, 0x41290000, 0x40b80000, 0x41938000, 0x41280000, 0x41150000, 0x40700000}, {0x40280000, 0x3ff80000, 0x40ca0000, 0x41c20000, 0x3fb80000, 0x408c0000, 0x418e0000, 0x41bf0000, 0x411a0000, 0x40780000}, {0x41a88000, 0x41690000, 0x40c40000, 0x41a70000, 0x41b48000, 0x41bf0000, 0x41bb0000, 0x41240000, 0x41cb0000, 0x40100000}};
static const int COUNTS[30] = {4, 5, 5, 4, 5, 5, 3, 5, 4, 4, 4, 3, 5, 3, 4, 4, 4, 3, 4, 5, 5, 3, 4, 4, 3, 3, 4, 5, 4, 4};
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
void entry(void) {
    DWORD token = gp_start();
    static const DWORD WIDTHS[2] = {0x3f800000, 0x3fc00000};
    static const DWORD M[3][6] = {{0x3f800000, 0, 0, 0x3f800000, 0, 0}, {0x3f5db3d7, 0x3f000000, 0xbf000000, 0x3f5db3d7, 0x41400000, 0x3f800000}, {0x3f400000, 0, 0, 0x3f800000, 0x3e800000, 0x3f000000}};
    DWORD k, w, m, kind;
    GPOBJ pen = 0, matrix = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(32, 32, 128, 0x26200a, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
    for (k = 0; k < 30; k++) for (kind = 0; kind < 5; kind++) for (w = 0; w < 2; w++) for (m = 0; m < 2; m++) {
        DWORD st;
        GdipCreatePen1(k & 1 ? 0x80ffffff : 0xffffffff, WIDTHS[w], 0, &pen);
        GdipCreateMatrix2(M[k % 3][0], M[k % 3][1], M[k % 3][2], M[k % 3][3], M[k % 3][4], M[k % 3][5], &matrix);
        GdipSetWorldTransform(g, matrix);
        GdipSetSmoothingMode(g, m == 0 ? 3 : 4);
        if (kind == 0) st = GdipDrawPolygon(g, pen, PTS[k], COUNTS[k]);
        else if (kind == 1) st = GdipDrawLines(g, pen, PTS[k], COUNTS[k]);
        else if (kind == 2) st = GdipDrawRectangle(g, pen, PTS[k][0], PTS[k][1], PTS[k][2], PTS[k][3]);
        else if (kind == 3) st = GdipDrawRectangles(g, pen, PTS[k], 2);
        else st = GdipDrawLine(g, pen, PTS[k][0], PTS[k][1], PTS[k][2], PTS[k][3]);
        row(k << 12 | kind << 8 | w << 4 | m, st);
        GdipDeletePen(pen);
        GdipDeleteMatrix(matrix);
    }
    {
        static const int Q[10] = {2, 3, 25, 6, 14, 28, 4, 20, 20, 2};
        static const DWORD R[16] = {0x41200000, 0x41200000, 0xc0800000, 0x41000000};
        static const int N[6] = {-1, 0, 1, 2, 3, 0};
        int i;
        GdipCreatePen1(0xffffffff, 0x3f800000, 0, &pen);
        GdipCreateMatrix2(0x3f800000, 0, 0, 0x3f800000, 0, 0, &matrix);
        GdipSetWorldTransform(g, matrix);
        for (i = 0; i < 5; i++) {
            row(0xe0000 | i, GdipDrawPolygonI(g, pen, Q, N[i]));
            row(0xe1000 | i, GdipDrawLinesI(g, pen, Q, N[i]));
            row(0xe2000 | i, GdipDrawRectangles(g, pen, R, N[i]));
        }
        row(0xe3000, GdipDrawPolygonI(g, 0, Q, 3));
        row(0xe3001, GdipDrawPolygonI(0, pen, Q, 3));
        row(0xe3002, GdipDrawRectangleI(g, 0, 1, 1, 5, 5));
        row(0xe3003, GdipDrawRectangleI(g, pen, 10, 10, 0, 5));
        row(0xe3004, GdipDrawRectangleI(g, pen, 10, 10, 5, 0));
        row(0xe3005, GdipDrawRectangleI(g, pen, 10, 10, -4, 8));
        row(0xe3006, GdipDrawLines(g, pen, 0, 3));
        row(0xe3007, GdipDrawRectangles(g, pen, 0, 1));
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
