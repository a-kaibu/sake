/*
 * 道のグラデーションの筆で長方形を塗った画素を出す。
 */
#include "gdiplus.h"
#include "gdipfam.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
IMPORT DWORD WINAPI GdipCreatePathGradientI(const int *points, int count, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetPathGradientCenterColor(GPOBJ brush, DWORD color);
IMPORT DWORD WINAPI GdipSetPathGradientSurroundColorsWithCount(GPOBJ brush, const DWORD *colors, int *count);
IMPORT DWORD WINAPI GdipFillRectangleI(GPOBJ g, GPOBJ brush, int x, int y, int w, int h);
IMPORT DWORD WINAPI GdipDeleteBrush(GPOBJ brush);
static DWORD canvas[64 * 64];
typedef struct { int n, m; int points[12]; DWORD center; DWORD around[6]; } Case;
static const Case CASES[12] = {
    {4, 1, {8, 8, 56, 8, 56, 56, 8, 56}, 0xffffffff, {0xff000000}},
    {3, 1, {4, 4, 60, 10, 20, 58}, 0xffffffff, {0xff000000}},
    {3, 3, {4, 4, 60, 10, 20, 58}, 0xffffffff, {0xffff0000, 0xff00ff00, 0xff0000ff}},
    {4, 4, {8, 8, 56, 8, 56, 56, 8, 56}, 0xff808080, {0xffff0000, 0xff00ff00, 0xff0000ff, 0xffffff00}},
    {5, 1, {58, 40, 55, 47, 9, 49, 44, 6, 58, 22}, 0xff31985d, {0xffd90475}},
    {4, 1, {59, 38, 57, 43, 55, 47, 6, 43}, 0xffad4a26, {0xff21ddb6}},
    {3, 1, {7, 18, 12, 11, 58, 22}, 0xffd630f1, {0xffbd04cf}},
    {6, 1, {58, 40, 50, 52, 37, 59, 7, 45, 4, 24, 5, 22}, 0xff276658, {0xfff8aa38}},
    {4, 4, {54, 48, 54, 48, 42, 57, 6, 19}, 0xff4ce422, {0xff12f037, 0xff7a70c3, 0xff4205b4, 0xff7769b1}},
    {4, 4, {4, 38, 4, 32, 4, 26, 36, 4}, 0xff66a787, {0xff03e430, 0xff90a958, 0xffbd87ad, 0xff98e277}},
    {4, 4, {33, 59, 4, 27, 7, 19, 23, 5}, 0xff0902c7, {0xffee05cd, 0xffbced20, 0xffe6cc3a, 0xffb64a08}},
    {3, 3, {52, 50, 7, 45, 33, 4}, 0xffe87555, {0xffeacbe2, 0xff2caf82, 0xfff46c69}},
};
void entry(void) {
    DWORD token; int k, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (k = 0; k < 12; k++) {
        const Case *c = &CASES[k];
        GPOBJ image = 0, g = 0, brush = 0;
        DWORD status; int n = c->m;
        for (i = 0; i < 64 * 64; i++) canvas[i] = 0;
        GdipCreateBitmapFromScan0(64, 64, 256, 0x26200a, (PIXEL_BYTE *)canvas, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipCreatePathGradientI(c->points, c->n, 4, &brush);
        GdipSetPathGradientCenterColor(brush, c->center);
        GdipSetPathGradientSurroundColorsWithCount(brush, c->around, &n);
        status = GdipFillRectangleI(g, brush, 0, 0, 64, 64);
        GdipDeleteBrush(brush);
        GdipDeleteGraphics(g);
        GdipDisposeImage(image);
        say("r "); say_hex((DWORD)k); say(" "); say_status(status); end_line();
        for (i = 0; i < 64 * 64; i++) if (canvas[i]) { say("p "); say_hex((DWORD)i); say(" "); say_hex(canvas[i]); end_line(); }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
