/*
 * 元の範囲を長さの単位で指定して絵を描いた画素を出す。
 */
#include "gdiplus.h"
#include "gdipfam.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRectRectI(GPOBJ g, GPOBJ image, int dx, int dy, int dw, int dh, int sx, int sy, int sw, int sh, int unit, void *attributes, void *callback, void *data);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipCreateMatrix2(DWORD a, DWORD b, DWORD c, DWORD d, DWORD x, DWORD y, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetWorldTransform(GPOBJ g, GPOBJ m);
IMPORT DWORD WINAPI GdipDeleteMatrix(GPOBJ m);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
static DWORD source[9 * 7], canvas[64 * 64];
static const int CASES[28][5] = {
    {0, 0, 0, 9, 7},
    {0, 1, 1, 3, 3},
    {0, 0, 0, 1, 1},
    {0, 0, 0, 72, 72},
    {0, 0, 0, 300, 300},
    {1, 0, 0, 9, 7},
    {1, 1, 1, 3, 3},
    {1, 0, 0, 1, 1},
    {1, 0, 0, 72, 72},
    {1, 0, 0, 300, 300},
    {2, 0, 0, 9, 7},
    {2, 1, 1, 3, 3},
    {2, 0, 0, 1, 1},
    {2, 0, 0, 72, 72},
    {2, 0, 0, 300, 300},
    {3, 0, 0, 72, 72},
    {3, 0, 0, 300, 300},
    {4, 0, 0, 9, 7},
    {4, 1, 1, 3, 3},
    {4, 0, 0, 1, 1},
    {4, 0, 0, 72, 72},
    {4, 0, 0, 300, 300},
    {5, 0, 0, 300, 300},
    {7, 0, 0, 9, 7},
    {7, 1, 1, 3, 3},
    {7, 0, 0, 1, 1},
    {7, 0, 0, 72, 72},
    {7, 0, 0, 300, 300},
};
void entry(void) {
    DWORD token; int k, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (i = 0; i < 63; i++) source[i] = 0xff000000u | (0x010100u * (DWORD)((i * 53 + i / 9 * 97) & 255)) | (DWORD)((i * 29 + i / 9 * 151) & 255);
    for (k = 0; k < 28; k++) {
        const int *c = CASES[k];
        GPOBJ from = 0, image = 0, g = 0;
        DWORD status;
        for (i = 0; i < 64 * 64; i++) canvas[i] = 0;
        GdipCreateBitmapFromScan0(9, 7, 36, 0x26200a, (PIXEL_BYTE *)source, &from);
        GdipCreateBitmapFromScan0(64, 64, 256, 0x26200a, (PIXEL_BYTE *)canvas, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipSetInterpolationMode(g, 5);
        status = GdipDrawImageRectRectI(g, from, 2, 2, 20, 20, c[1], c[2], c[3], c[4], c[0], 0, 0, 0);
        GdipDeleteGraphics(g);
        GdipDisposeImage(image);
        GdipDisposeImage(from);
        say("r "); say_hex((DWORD)k); say(" "); say_status(status); end_line();
        for (i = 0; i < 64 * 64; i++) if (canvas[i]) { say("p "); say_hex((DWORD)i); say(" "); say_hex(canvas[i]); end_line(); }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
