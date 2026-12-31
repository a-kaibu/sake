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
static const DWORD PS[16][14] = {{0x41ba0000, 0x412c0000, 0x41ac0000, 0x419a0000, 0x41b60000, 0x41da0000, 0x41740000, 0x41200000, 0x41be0000, 0x41540000, 0x41ea0000, 0x41b20000, 0x41400000, 0x3fc00000},
{0x417c0000, 0x41440000, 0x40c80000, 0x41a40000, 0x40900000, 0x41860000, 0x40300000, 0x40f80000, 0x41cc0000, 0x41200000, 0x40a00000, 0x41c40000, 0x410c0000, 0x41580000},
{0x41580000, 0x41e60000, 0x41860000, 0x40600000, 0x40c80000, 0x41740000, 0x415c0000, 0x41940000, 0x411c0000, 0x41ea0000, 0x40a80000, 0x41d80000, 0x416c0000, 0x41e40000},
{0x41940000, 0x411c0000, 0x41bc0000, 0x41640000, 0x41440000, 0x41b60000, 0x41ea0000, 0x41500000, 0x41040000, 0x40b80000, 0x40600000, 0x40d00000, 0x40b80000, 0x41040000},
{0x41b00000, 0x41040000, 0x3fa00000, 0x41840000, 0x41dc0000, 0x419e0000, 0x40d80000, 0x41140000, 0x41200000, 0x3f800000, 0x40b00000, 0x41640000, 0x41900000, 0x414c0000},
{0x41a40000, 0x41980000, 0x41300000, 0x40a00000, 0x41b80000, 0x41e20000, 0x418a0000, 0x41a60000, 0x41ae0000, 0x41b40000, 0x41c40000, 0x40200000, 0x41780000, 0x41ee0000},
{0x41e60000, 0x41ce0000, 0x41e60000, 0x41b60000, 0x41d40000, 0x41960000, 0x41580000, 0x41580000, 0x415c0000, 0x41580000, 0x40880000, 0x41820000, 0x41aa0000, 0x415c0000},
{0x40300000, 0x40e00000, 0x40400000, 0x40f00000, 0x41700000, 0x40c00000, 0x40900000, 0x413c0000, 0x41a00000, 0x40200000, 0x40880000, 0x3f800000, 0x41980000, 0x40b80000},
{0x41900000, 0x40800000, 0x41480000, 0x41a40000, 0x3fe00000, 0x40500000, 0x41e60000, 0x40f00000, 0x41a40000, 0x41500000, 0x40b80000, 0x41aa0000, 0x41100000, 0x41400000},
{0x41a20000, 0x41480000, 0x41800000, 0x40980000, 0x40900000, 0x41e00000, 0x41840000, 0x417c0000, 0x41820000, 0x41820000, 0x412c0000, 0x40600000, 0x40b00000, 0x40880000},
{0x41c60000, 0x413c0000, 0x41c40000, 0x41140000, 0x41820000, 0x41dc0000, 0x41b80000, 0x40c00000, 0x418c0000, 0x3fc00000, 0x40f00000, 0x418e0000, 0x41480000, 0x40b00000},
{0x41b80000, 0x41920000, 0x3fe00000, 0x41ca0000, 0x418e0000, 0x41280000, 0x41ac0000, 0x41e40000, 0x40700000, 0x41ba0000, 0x41e00000, 0x41140000, 0x418c0000, 0x41480000},
{0x40c80000, 0x41440000, 0x41cc0000, 0x41000000, 0x41900000, 0x41920000, 0x41ce0000, 0x41880000, 0x41380000, 0x41aa0000, 0x41000000, 0x41a40000, 0x41d60000, 0x41d00000},
{0x41ca0000, 0x41e20000, 0x40e00000, 0x41d60000, 0x41080000, 0x41d80000, 0x415c0000, 0x41c40000, 0x41d40000, 0x41040000, 0x40e80000, 0x418c0000, 0x41860000, 0x41440000},
{0x41c20000, 0x3fe00000, 0x3fe00000, 0x41d20000, 0x411c0000, 0x41800000, 0x41140000, 0x40e00000, 0x41b80000, 0x41a20000, 0x41400000, 0x41740000, 0x41d60000, 0x41c00000},
{0x41400000, 0x41480000, 0x40600000, 0x41000000, 0x40880000, 0x41040000, 0x41800000, 0x40e80000, 0x413c0000, 0x40f00000, 0x41820000, 0x41a60000, 0x41ee0000, 0x41a40000}};
IMPORT DWORD WINAPI GdipSetPixelOffsetMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipGetPixelOffsetMode(GPOBJ g, int *mode);
IMPORT DWORD WINAPI GdipDrawLine(GPOBJ g, GPOBJ p, DWORD a, DWORD b, DWORD c, DWORD d);
IMPORT DWORD WINAPI GdipFillRectangle(GPOBJ g, GPOBJ br, DWORD x, DWORD y, DWORD w, DWORD h);
IMPORT DWORD WINAPI GdipFillEllipse(GPOBJ g, GPOBJ br, DWORD x, DWORD y, DWORD w, DWORD h);
IMPORT DWORD WINAPI GdipSetClipRect(GPOBJ g, DWORD x, DWORD y, DWORD w, DWORD h, int mode);
IMPORT DWORD WINAPI GdipResetClip(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawRectangle(GPOBJ g, GPOBJ p, DWORD x, DWORD y, DWORD w, DWORD h);
static void say_mode(DWORD st, int v) { say("m "); say_hex(st); say(" "); say_hex((DWORD)v); end_line(); gp_flush(); }
void entry(void) {
    DWORD token = gp_start();
    static const DWORD M[2][6] = {{0x3f800000, 0, 0, 0x3f800000, 0, 0}, {0x3f5db3d7, 0x3f000000, 0xbf000000, 0x3f5db3d7, 0x41400000, 0x3f800000}};
    static const int MODES[7] = {-1, 0, 1, 2, 3, 4, 5};
    DWORD k, m, t, mode, kind;
    GPOBJ pen = 0, brush = 0, matrix = 0;
    int v = 99, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(32, 32, 128, 0x26200a, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
    { DWORD st0 = GdipGetPixelOffsetMode(g, &v); say_mode(st0, v); }
    for (i = 0; i < 7; i++) {
        DWORD st = GdipSetPixelOffsetMode(g, MODES[i]);
        v = 99;
        say_mode(st, 0);
        st = GdipGetPixelOffsetMode(g, &v);
        say_mode(st, v);
    }
    say_mode(GdipSetPixelOffsetMode(0, 4), 0);
    { DWORD st1 = GdipGetPixelOffsetMode(0, &v); say_mode(st1, v); }
    say_mode(GdipGetPixelOffsetMode(g, 0), 0);
    for (k = 0; k < 16; k++) for (mode = 1; mode < 5; mode += 1) for (kind = 0; kind < 6; kind++) for (m = 0; m < 2; m++) {
        DWORD st;
        t = k & 1;
        GdipCreatePen1(0xffffffff, 0x3f800000, 0, &pen);
        GdipCreateSolidFill(0xffffffff, &brush);
        GdipCreateMatrix2(M[t][0], M[t][1], M[t][2], M[t][3], M[t][4], M[t][5], &matrix);
        GdipSetWorldTransform(g, matrix);
        GdipSetSmoothingMode(g, m == 0 ? 3 : 4);
        GdipSetPixelOffsetMode(g, (int)mode);
        if (kind == 0) st = GdipFillRectangle(g, brush, RS[k][0], RS[k][1], RS[k][2], RS[k][3]);
        else if (kind == 1) st = GdipDrawLine(g, pen, RS[k][0], RS[k][1], RS[k][4], RS[k][5]);
        else if (kind == 2) st = GdipFillEllipse(g, brush, RS[k][0], RS[k][1], RS[k][2], RS[k][3]);
        else if (kind == 3) st = GdipDrawEllipse(g, pen, RS[k][0], RS[k][1], RS[k][2], RS[k][3]);
        else if (kind == 4) st = GdipDrawRectangle(g, pen, RS[k][0], RS[k][1], RS[k][2], RS[k][3]);
        else st = GdipDrawBezier(g, pen, PS[k][0], PS[k][1], PS[k][2], PS[k][3], PS[k][4], PS[k][5], PS[k][6], PS[k][7]);
        row(k << 12 | mode << 8 | kind << 4 | m, st);
        GdipDeletePen(pen);
        GdipDeleteBrush(brush);
        GdipDeleteMatrix(matrix);
    }
    for (k = 0; k < 16; k++) for (kind = 0; kind < 4; kind += 2) for (m = 0; m < 2; m++) {
        static const DWORD C[4] = {0x40a9999a, 0x40b33333, 0x41133333, 0x412a6666};
        DWORD st;
        GdipCreateSolidFill(0xffffffff, &brush);
        GdipCreateMatrix2(M[0][0], M[0][1], M[0][2], M[0][3], M[0][4], M[0][5], &matrix);
        GdipSetWorldTransform(g, matrix);
        GdipSetSmoothingMode(g, m == 0 ? 3 : 4);
        GdipSetPixelOffsetMode(g, 1);
        GdipSetClipRect(g, C[0], C[1], C[2], C[3], 0);
        GdipSetPixelOffsetMode(g, (kind & 2) ? 4 : 1);
        st = GdipFillEllipse(g, brush, RS[k][0], RS[k][1], RS[k][2], RS[k][3]);
        row(k << 12 | 7 << 8 | kind << 4 | m, st);
        GdipResetClip(g);
        GdipDeleteBrush(brush);
        GdipDeleteMatrix(matrix);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
