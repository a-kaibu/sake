/*
 * 16 ビット (555・565・1555)、48・64 ビットの色の絵 を GdipDrawImageRectI で描いた画素を出す。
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
static unsigned char source[24 * 16 * 8];
static DWORD canvas[48 * 40];
void entry(void) {
    /* 色の並び、1 行のバイト数 */
    static const DWORD FORMS[6][2] = {{0x21005, 48}, {0x21006, 48}, {0x61007, 48}, {0x10300c, 144}, {0x34400d, 192}, {0x1c400e, 192}};
    static const int MODES[5] = {5, 3, 4, 6, 7};
    static const int SIZES[3][2] = {{24, 16}, {40, 30}, {10, 7}};
    DWORD token; int f, m, z, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    SetLastError(MARK);
    for (i = 0; i < 24 * 16 * 8; i++) {
        DWORD v = (DWORD)i * 2654435761u + 0x12345678u;
        source[i] = (unsigned char)(v >> 16);
        /* 48・64 ビットの成分は 0 から 8192 */
        if (i % 2 == 1) source[i] &= 0x1f;
    }
    for (f = 0; f < 6; f++) for (m = 0; m < 5; m++) for (z = 0; z < 3; z++) {
        GPOBJ from = 0, image = 0, g = 0;
        DWORD st, sum = 2166136261u;
        for (i = 0; i < 48 * 40; i++) canvas[i] = 0;
        GdipCreateBitmapFromScan0(24, 16, FORMS[f][1], FORMS[f][0], (PIXEL_BYTE *)source, &from);
        GdipCreateBitmapFromScan0(48, 40, 192, 0x26200a, (PIXEL_BYTE *)canvas, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipSetInterpolationMode(g, MODES[m]);
        st = GdipDrawImageRectI(g, from, 2, 2, SIZES[z][0], SIZES[z][1]);
        for (i = 0; i < 48 * 40; i++) sum = (sum ^ canvas[i]) * 16777619u;
        say("r "); say_hex((DWORD)(f << 8 | m << 4 | z)); say(" "); say_status(st); say(" "); say_hex(sum);
        say(" "); say_hex(canvas[2 * 48 + 2]); say(" "); say_hex(canvas[5 * 48 + 9]); end_line();
        GdipDeleteGraphics(g);
        GdipDisposeImage(image);
        GdipDisposeImage(from);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
