/*
 * 高品質の補間と双三次を、移動と拡大の変換の下の GdipDrawImageRectI で描いた画素を出す。
 */
#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRectRectI(GPOBJ g, GPOBJ image, int dx, int dy, int dw, int dh, int sx, int sy, int sw, int sh, int unit, GPOBJ attributes, void *callback, void *data);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, DWORD x, DWORD y, int order);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, DWORD x, DWORD y, int order);
IMPORT DWORD WINAPI GdipDrawImageRectI(GPOBJ g, GPOBJ image, int x, int y, int w, int h);
IMPORT DWORD WINAPI GdipCreateImageAttributes(GPOBJ *made);
IMPORT DWORD WINAPI GdipDisposeImageAttributes(GPOBJ attributes);
IMPORT DWORD WINAPI GdipSetImageAttributesWrapMode(GPOBJ attributes, int wrap, DWORD color, int clamp);
static DWORD source[64 * 16], canvas[48 * 40];
void entry(void) {
    static const int MODES[3] = {4, 6, 7};
        /* 元の幅と高さ、描く先の幅と高さ。最後は幅を 2 分の 1 にする長い絵 */
    static const int SIZES[4][4] = {{24, 16, 10, 7}, {24, 16, 40, 30}, {24, 16, 13, 9}, {24, 16, 12, 8}};
    /* 移動 x、移動 y、倍率 x、倍率 y (単精度のビット列) */
    static const DWORD FORMS[4][4] = {
        {0x40a00000u, 0x40400000u, 0x3f800000u, 0x3f800000u}, {0, 0, 0x40000000u, 0x40000000u},
        {0x40800000u, 0x40000000u, 0x3f000000u, 0x3f000000u}, {0x40c00000u, 0x40800000u, 0x3fc00000u, 0x3fc00000u}};
    DWORD token; int m, w, z, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    SetLastError(MARK);
    for (i = 0; i < 64 * 16; i++) {
        DWORD v = (DWORD)i * 2654435761u + 0x12345678u;
        source[i] = 0xff000000u | (v >> 8);
        if (i % 7 == 3) source[i] &= 0x80ffffffu;
    }
    for (m = 0; m < 3; m++) for (w = 0; w < 4; w++) for (z = 0; z < 4; z++) {
        /* 元の幅と高さ、描く先の幅と高さ */
        GPOBJ from = 0, image = 0, g = 0;
        DWORD st, sum = 2166136261u;
        /* 変換した後の大きさが整数にならない組は描けないので除く */
        if (w >= 2 && (z == 0 || z == 2)) continue;
        for (i = 0; i < 48 * 40; i++) canvas[i] = 0;
        GdipCreateBitmapFromScan0(SIZES[z][0], SIZES[z][1], 256, 0x26200a, (PIXEL_BYTE *)source, &from);
        GdipCreateBitmapFromScan0(48, 40, 192, 0x26200a, (PIXEL_BYTE *)canvas, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipSetInterpolationMode(g, MODES[m]);
        GdipTranslateWorldTransform(g, FORMS[w][0], FORMS[w][1], 0);
        GdipScaleWorldTransform(g, FORMS[w][2], FORMS[w][3], 0);
        st = GdipDrawImageRectI(g, from, 2, 2, SIZES[z][2], SIZES[z][3]);
        for (i = 0; i < 48 * 40; i++) sum = (sum ^ canvas[i]) * 16777619u;
        say("r "); say_hex((DWORD)(m << 8 | w << 4 | z)); say(" "); say_status(st); say(" "); say_hex(sum);
        say(" "); say_hex(canvas[5 * 48 + 9]); end_line();
        GdipDeleteGraphics(g);
        GdipDisposeImage(image);
        GdipDisposeImage(from);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
