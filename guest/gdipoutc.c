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
void entry(void) {
    DWORD token = gp_start();
    static const DWORD WIDTHS[2] = {0x3f800000, 0x3fc00000};
    static const DWORD M[2][6] = {{0x3f800000, 0, 0, 0x3f800000, 0, 0}, {0x3f5db3d7, 0x3f000000, 0xbf000000, 0x3f5db3d7, 0x41400000, 0x3f800000}};
    static const PIXEL_BYTE TYPES[7] = {0, 3, 3, 3, 1, 1, 0x81};
    DWORD k, w, m, kind;
    GPOBJ pen = 0, matrix = 0, brush = 0, path = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(32, 32, 128, 0x26200a, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
    for (k = 0; k < 16; k++) for (kind = 0; kind < 6; kind++) for (w = 0; w < 2; w++) for (m = 0; m < 2; m++) {
        DWORD st = 0, t = k & 1;
        if (kind == 0 && w) continue;
        GdipCreatePen1(k & 2 ? 0x80ffffff : 0xffffffff, WIDTHS[w], 0, &pen);
        GdipCreateSolidFill(k & 2 ? 0x80ffffff : 0xffffffff, &brush);
        GdipCreateMatrix2(M[t][0], M[t][1], M[t][2], M[t][3], M[t][4], M[t][5], &matrix);
        GdipSetWorldTransform(g, matrix);
        GdipSetSmoothingMode(g, m == 0 ? 3 : 4);
        if (kind == 0) st = GdipFillRectangles(g, brush, RS[k], 2);
        else if (kind == 1) st = GdipDrawEllipse(g, pen, RS[k][0], RS[k][1], RS[k][2], RS[k][3]);
        else if (kind == 2) st = GdipDrawBezier(g, pen, PS[k][0], PS[k][1], PS[k][2], PS[k][3], PS[k][4], PS[k][5], PS[k][6], PS[k][7]);
        else {
            GdipCreatePath(0, &path);
            if (kind == 3) { GdipAddPathEllipse(path, RS[k][0], RS[k][1], RS[k][2], RS[k][3]); GdipAddPathRectangle(path, RS[k][4], RS[k][5], RS[k][6], RS[k][7]); }
            else if (kind == 4) GdipAddPathRectangle(path, RS[k][4], RS[k][5], RS[k][6], RS[k][7]);
            else { GdipDeletePath(path); GdipCreatePath2(PS[k], TYPES, 7, 0, &path); }
            st = GdipDrawPath(g, pen, path);
            GdipDeletePath(path);
        }
        row(k << 12 | kind << 8 | w << 4 | m, st);
        GdipDeletePen(pen);
        GdipDeleteBrush(brush);
        GdipDeleteMatrix(matrix);
    }
    row(0xe0000, GdipDrawEllipse(g, 0, 0, 0, 0, 0));
    GdipCreatePen1(0xffffffff, 0x3f800000, 0, &pen);
    row(0xe0001, GdipDrawEllipse(g, pen, 0x41000000, 0x41000000, 0, 0x41000000));
    row(0xe0002, GdipDrawEllipse(g, pen, 0x41000000, 0x41000000, 0xc1000000, 0x41000000));
    row(0xe0003, GdipDrawPath(g, pen, 0));
    row(0xe0004, GdipDrawPath(g, 0, 0));
    GdipCreatePath(0, &path);
    row(0xe0005, GdipDrawPath(g, pen, path));
    row(0xe0006, GdipFillRectangles(g, pen, RS[0], 0));
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
