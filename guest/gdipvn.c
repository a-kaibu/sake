#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
// GdipDrawImageRectRectI の最近傍の縦の対応。高さ sh の範囲を高さ h に描き、列の画素を出す。
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRectRectI(GPOBJ g, GPOBJ image, int dx, int dy, int dw, int dh, int sx, int sy, int sw, int sh, int unit, GPOBJ attributes, void *callback, void *data);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);

static DWORD source[64], canvas[64 * 2];

static void one(int sy, int sh, int y, int h) {
    GPOBJ from = 0, image = 0, g = 0;
    int i; DWORD status;
    for (i = 0; i < 64; i++) source[i] = 0xff000000u | (DWORD)(i * 3 + 10);
    for (i = 0; i < 128; i++) canvas[i] = 0xff000000u;
    GdipCreateBitmapFromScan0(1, 64, 4, 0x26200a, (PIXEL_BYTE *)source, &from);
    GdipCreateBitmapFromScan0(2, 64, 8, 0x26200a, (PIXEL_BYTE *)canvas, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipSetInterpolationMode(g, 5);
    status = GdipDrawImageRectRectI(g, from, 0, y, 1, h, 0, sy, 1, sh, 2, 0, 0, 0);
    say_hex((DWORD)(sy << 16 | sh)); say(" "); say_hex((DWORD)y); say(" "); say_hex((DWORD)h); say(" "); say_status(status);
    for (i = 0; i < 64; i++) { say(" "); say_hex(canvas[i * 2] & 255); }
    end_line();
    GdipDeleteGraphics(g);
    GdipDisposeImage(image);
    GdipDisposeImage(from);
}

void entry(void) {
    static const int SH[8] = {3, 5, 7, 9, 11, 13, 14, 21};
    static const int Y[5] = {-7, -2, 0, 3, 11};
    DWORD token; int s, h, a;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (s = 0; s < 8; s++)
        for (h = 1; h <= 40; h++) one(0, SH[s], 0, h);
    for (a = 0; a < 5; a++)
        for (h = 6; h <= 30; h += 4) { one(2, 7, Y[a], h); one(5, 14, Y[a], h); }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
