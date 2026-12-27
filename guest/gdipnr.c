/*
 * 切り出し指定と裏返しを組み合わせた GdipDrawImageRectRectI で描いた画素を出す。
 */
#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRectRectI(GPOBJ g, GPOBJ image, int dx, int dy, int dw, int dh, int sx, int sy, int sw, int sh, int unit, GPOBJ attributes, void *callback, void *data);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipDrawImageRectI(GPOBJ g, GPOBJ image, int x, int y, int w, int h);
IMPORT DWORD WINAPI GdipCreateImageAttributes(GPOBJ *made);
IMPORT DWORD WINAPI GdipDisposeImageAttributes(GPOBJ attributes);
IMPORT DWORD WINAPI GdipSetImageAttributesWrapMode(GPOBJ attributes, int wrap, DWORD color, int clamp);
static DWORD source[64 * 16], canvas[48 * 40];
void entry(void) {
    static const int MODES[2] = {5, 3};
    static const int RECTS[14][8] = {{30, 2, -24, 16, 0, 0, 24, 16}, {2, 30, 24, -16, 0, 0, 24, 16}, {2, 2, 24, 16, 24, 0, -24, 16}, {2, 2, 24, 16, 0, 16, 24, -16}, {30, 30, -24, -16, 24, 16, -24, -16}, {30, 2, -16, 12, 4, 2, 16, 12}, {2, 2, 16, 12, 20, 2, -16, 12}, {2, 2, 16, 12, 4, 14, 16, -12}, {40, 2, -33, 20, 3, 1, 11, 7}, {2, 2, 33, 20, 14, 1, -11, 7}, {2, 38, 30, -25, 14, 8, -11, -7}, {40, 2, -24, 16, 24, 0, -24, 16}, {2, 2, 30, 20, 8, 0, -8, 16}, {30, 2, -8, 16, 0, 0, 8, 16}};
    DWORD token; int m, z, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    SetLastError(MARK);
    for (i = 0; i < 64 * 16; i++) {
        DWORD v = (DWORD)i * 2654435761u + 0x12345678u;
        source[i] = 0xff000000u | (v >> 8);
        if (i % 7 == 3) source[i] &= 0x80ffffffu;
    }
    for (m = 0; m < 2; m++) for (z = 0; z < 14; z++) {
        GPOBJ from = 0, image = 0, g = 0;
        DWORD st, sum = 2166136261u;
        for (i = 0; i < 48 * 40; i++) canvas[i] = 0;
        GdipCreateBitmapFromScan0(24, 16, 256, 0x26200a, (PIXEL_BYTE *)source, &from);
        GdipCreateBitmapFromScan0(48, 40, 192, 0x26200a, (PIXEL_BYTE *)canvas, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipSetInterpolationMode(g, MODES[m]);
        st = GdipDrawImageRectRectI(g, from, RECTS[z][0], RECTS[z][1], RECTS[z][2], RECTS[z][3], RECTS[z][4], RECTS[z][5], RECTS[z][6], RECTS[z][7], 2, 0, 0, 0);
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
