/*
 * 反転や回転の絵に色の行列と透過色を指定した GdipDrawImageRectRectI で描いた画素を出す。
 */
#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRectRectI(GPOBJ g, GPOBJ image, int dx, int dy, int dw, int dh, int sx, int sy, int sw, int sh, int unit, GPOBJ attributes, void *callback, void *data);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, DWORD dx, DWORD dy, int order);
IMPORT DWORD WINAPI GdipRotateWorldTransform(GPOBJ g, DWORD angle, int order);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, DWORD sx, DWORD sy, int order);
IMPORT DWORD WINAPI GdipDrawImageRectI(GPOBJ g, GPOBJ image, int x, int y, int w, int h);
IMPORT DWORD WINAPI GdipCreateImageAttributes(GPOBJ *made);
IMPORT DWORD WINAPI GdipDisposeImageAttributes(GPOBJ attributes);
IMPORT DWORD WINAPI GdipSetImageAttributesColorMatrix(GPOBJ attributes, int type, int enable, const DWORD *color, const DWORD *gray, int flags);
IMPORT DWORD WINAPI GdipSetImageAttributesColorKeys(GPOBJ attributes, int type, int enable, DWORD low, DWORD high);
IMPORT DWORD WINAPI GdipSetImageAttributesWrapMode(GPOBJ attributes, int wrap, DWORD color, int clamp);
static DWORD source[64 * 16], canvas[48 * 40];
/* 赤と青を入れ替えて半分の不透明度にする。 */
static const DWORD MATRIX[25] = {0, 0, 0x3F800000u, 0, 0, 0, 0x3F800000u, 0, 0, 0, 0x3F800000u, 0, 0, 0, 0, 0, 0, 0, 0x3F000000u, 0, 0, 0, 0, 0, 0x3F800000u};
void entry(void) {
    static const int MODES[2] = {5, 3};
    static const int RECTS[5][8] = {{4, 4, 22, 14, 3, 1, 11, 7}, {2, 2, 11, 7, 5, 4, 11, 7}, {3, 3, 20, 16, 14, 8, 8, 6}, {0, 0, 24, 16, 0, 0, 24, 16}, {2, 3, 13, 9, 12, 2, 9, 13}};
    static const DWORD WORLDS[6][5] = {{0x42400000u, 0x00000000u, 0x00000000u, 0xBF800000u, 0x3F800000u}, {0x41F00000u, 0x00000000u, 0x42B40000u, 0x3F800000u, 0x3F800000u}, {0x41C00000u, 0x41200000u, 0x41F00000u, 0x3F800000u, 0x3F800000u}, {0x42380000u, 0x40000000u, 0x00000000u, 0xC0000000u, 0x3FC00000u}, {0x42300000u, 0x42100000u, 0x43340000u, 0x3F800000u, 0x3F800000u}, {0x00000000u, 0x42180000u, 0xC2340000u, 0x3FA00000u, 0x3FA00000u}};
    DWORD token; int m, z, t, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    SetLastError(MARK);
    for (i = 0; i < 64 * 16; i++) {
        DWORD v = (DWORD)i * 2654435761u + 0x12345678u;
        source[i] = 0xff000000u | (v >> 8);
        if (i % 7 == 3) source[i] &= 0x80ffffffu;
    }
    for (m = 0; m < 2; m++) for (t = 0; t < 6; t++) for (z = 0; z < 5; z++) {
        /* 軸に沿わない変換の双線形は描く形に含めない (t = 2 と 5)。 */
        if (m == 1 && (t == 2 || t == 5)) continue;
        GPOBJ from = 0, image = 0, g = 0, attributes = 0;
        DWORD st, sum = 2166136261u;
        for (i = 0; i < 48 * 40; i++) canvas[i] = 0;
        GdipCreateBitmapFromScan0(24, 16, 256, 0x26200a, (PIXEL_BYTE *)source, &from);
        GdipCreateBitmapFromScan0(48, 40, 192, 0x26200a, (PIXEL_BYTE *)canvas, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipSetInterpolationMode(g, MODES[m]);
        GdipCreateImageAttributes(&attributes);
        if (z & 1) GdipSetImageAttributesColorKeys(attributes, 0, 1, 0xff000000u, 0xff7fffffu);
        else GdipSetImageAttributesColorMatrix(attributes, 0, 1, MATRIX, 0, 0);
        GdipTranslateWorldTransform(g, WORLDS[t][0], WORLDS[t][1], 0);
        GdipRotateWorldTransform(g, WORLDS[t][2], 0);
        GdipScaleWorldTransform(g, WORLDS[t][3], WORLDS[t][4], 0);
        st = GdipDrawImageRectRectI(g, from, RECTS[z][0], RECTS[z][1], RECTS[z][2], RECTS[z][3], RECTS[z][4], RECTS[z][5], RECTS[z][6], RECTS[z][7], 2, attributes, 0, 0);
        for (i = 0; i < 48 * 40; i++) sum = (sum ^ canvas[i]) * 16777619u;
        say("r "); say_hex((DWORD)(m << 16 | t << 8 | z)); say(" "); say_status(st); say(" "); say_hex(sum); end_line();
        GdipDisposeImageAttributes(attributes);
        GdipDeleteGraphics(g);
        GdipDisposeImage(image);
        GdipDisposeImage(from);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
