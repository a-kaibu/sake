/*
 * GdipDrawImagePointsI と GdipDrawImagePointsRectI で描いた画素を出す。
 */
#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRectRectI(GPOBJ g, GPOBJ image, int dx, int dy, int dw, int dh, int sx, int sy, int sw, int sh, int unit, GPOBJ attributes, void *callback, void *data);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipDrawImagePointsI(GPOBJ g, GPOBJ image, const int *points, int count);
IMPORT DWORD WINAPI GdipDrawImagePointsRectI(GPOBJ g, GPOBJ image, const int *points, int count, int sx, int sy, int sw, int sh, int unit, GPOBJ attributes, void *callback, void *data);
IMPORT DWORD WINAPI GdipDrawImageRectI(GPOBJ g, GPOBJ image, int x, int y, int w, int h);
IMPORT DWORD WINAPI GdipCreateImageAttributes(GPOBJ *made);
IMPORT DWORD WINAPI GdipDisposeImageAttributes(GPOBJ attributes);
IMPORT DWORD WINAPI GdipSetImageAttributesWrapMode(GPOBJ attributes, int wrap, DWORD color, int clamp);
static DWORD source[64 * 16], canvas[48 * 40];
void entry(void) {
    static const int MODES[2] = {5, 3};
    static const int RECTS[10][10] = {{4, 4, 28, 4, 4, 20, 0, 0, 24, 16}, {4, 4, 37, 4, 4, 30, 0, 0, 24, 16}, {28, 4, 4, 4, 28, 20, 0, 0, 24, 16}, {4, 20, 28, 20, 4, 4, 0, 0, 24, 16}, {30, 2, 30, 26, 14, 2, 0, 0, 24, 16}, {8, 2, 36, 8, 2, 26, 0, 0, 24, 16}, {20, 2, 40, 20, 4, 18, 3, 1, 11, 7}, {4, 4, 26, 4, 4, 18, 3, 1, 11, 7}, {30, 30, 8, 30, 30, 6, 14, 8, 8, 6}, {6, 8, 30, 2, 12, 30, 0, 0, 24, 16}};
    DWORD token; int m, z, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    SetLastError(MARK);
    for (i = 0; i < 64 * 16; i++) {
        DWORD v = (DWORD)i * 2654435761u + 0x12345678u;
        source[i] = 0xff000000u | (v >> 8);
        if (i % 7 == 3) source[i] &= 0x80ffffffu;
    }
    for (m = 0; m < 2; m++) for (z = 0; z < 10; z++) {
        /* 斜めの回転へ元の範囲を指定する双線形 (z = 6) は描く形に含めない。 */
        if (m == 1 && z == 6) continue;
        GPOBJ from = 0, image = 0, g = 0;
        DWORD st, sum = 2166136261u;
        for (i = 0; i < 48 * 40; i++) canvas[i] = 0;
        GdipCreateBitmapFromScan0(24, 16, 256, 0x26200a, (PIXEL_BYTE *)source, &from);
        GdipCreateBitmapFromScan0(48, 40, 192, 0x26200a, (PIXEL_BYTE *)canvas, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipSetInterpolationMode(g, MODES[m]);
        st = RECTS[z][6] == 0 && RECTS[z][8] == 24 ? GdipDrawImagePointsI(g, from, RECTS[z], 3) : GdipDrawImagePointsRectI(g, from, RECTS[z], 3, RECTS[z][6], RECTS[z][7], RECTS[z][8], RECTS[z][9], 2, 0, 0, 0);
        for (i = 0; i < 48 * 40; i++) sum = (sum ^ canvas[i]) * 16777619u;
        say("r "); say_hex((DWORD)(m << 8 | z)); say(" "); say_status(st); say(" "); say_hex(sum); end_line();
        GdipDeleteGraphics(g);
        GdipDisposeImage(image);
        GdipDisposeImage(from);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
