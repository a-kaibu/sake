/*
 * 高品質の補間と双三次を、絵の全体を元の範囲にして折り返し指定を付けた GdipDrawImageRectRectI で描いた画素を出す。
 */
#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRectRectI(GPOBJ g, GPOBJ image, int dx, int dy, int dw, int dh, int sx, int sy, int sw, int sh, int unit, GPOBJ attributes, void *callback, void *data);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipCreateImageAttributes(GPOBJ *made);
IMPORT DWORD WINAPI GdipDisposeImageAttributes(GPOBJ attributes);
IMPORT DWORD WINAPI GdipSetImageAttributesWrapMode(GPOBJ attributes, int wrap, DWORD color, int clamp);
static DWORD source[64 * 16], canvas[48 * 40];
void entry(void) {
    static const int MODES[3] = {4, 6, 7};
    static const int WRAPS[6] = {-1, 0, 1, 2, 3, 4};
    /* 元の幅と高さ、描く先の幅と高さ。最後は幅を 2 分の 1 にする長い絵 */
    static const int SIZES[5][4] = {{24, 16, 10, 7}, {24, 16, 40, 30}, {24, 16, 13, 9}, {24, 16, 12, 8}, {64, 16, 32, 8}};
    DWORD token; int m, w, z, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    SetLastError(MARK);
    for (i = 0; i < 64 * 16; i++) {
        DWORD v = (DWORD)i * 2654435761u + 0x12345678u;
        source[i] = 0xff000000u | (v >> 8);
        if (i % 7 == 3) source[i] &= 0x80ffffffu;
    }
    for (m = 0; m < 3; m++) for (w = 0; w < 6; w++) for (z = 0; z < 5; z++) {
        GPOBJ from = 0, image = 0, g = 0, a = 0;
        DWORD st, sum = 2166136261u;
        /* 高品質の補間の Clamp は、外の色の混ぜ方が分かっていないので測らない */
        if (WRAPS[w] == 4 && MODES[m] != 4) continue;
        for (i = 0; i < 48 * 40; i++) canvas[i] = 0;
        GdipCreateBitmapFromScan0(SIZES[z][0], SIZES[z][1], 256, 0x26200a, (PIXEL_BYTE *)source, &from);
        GdipCreateBitmapFromScan0(48, 40, 192, 0x26200a, (PIXEL_BYTE *)canvas, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipSetInterpolationMode(g, MODES[m]);
        if (WRAPS[w] >= 0) {
            GdipCreateImageAttributes(&a);
            GdipSetImageAttributesWrapMode(a, WRAPS[w], 0x80ff00ff, 0);
        }
        st = GdipDrawImageRectRectI(g, from, 3, 2, SIZES[z][2], SIZES[z][3], 0, 0, SIZES[z][0], SIZES[z][1], 2, a, 0, 0);
        for (i = 0; i < 48 * 40; i++) sum = (sum ^ canvas[i]) * 16777619u;
        say("r "); say_hex((DWORD)(m << 8 | w << 4 | z)); say(" "); say_status(st); say(" "); say_hex(sum);
        say(" "); say_hex(canvas[2 * 48 + 3]); say(" "); say_hex(canvas[5 * 48 + 9]); end_line();
        GdipDeleteGraphics(g);
        GdipDisposeImage(image);
        GdipDisposeImage(from);
        if (a) GdipDisposeImageAttributes(a);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
