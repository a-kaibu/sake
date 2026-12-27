/*
 * 高品質の補間と双三次を、絵の一部を元の範囲にして折り返し指定も付けた GdipDrawImageRectRectI で描いた画素を出す。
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
static DWORD source[24 * 16], canvas[48 * 40];
void entry(void) {
    static const int MODES[3] = {4, 6, 7};
    static const int WRAPS[4] = {-1, 3, 0, 4};
    static const int RECTS[3][4] = {{1, 1, 13, 9}, {5, 3, 13, 9}, {9, 5, 13, 9}};
    static const int SIZES[4][2] = {{10, 7}, {40, 30}, {12, 8}};
    DWORD token; int m, w, r, s, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    SetLastError(MARK);
    for (i = 0; i < 24 * 16; i++) {
        DWORD v = (DWORD)i * 2654435761u + 0x12345678u;
        source[i] = 0xff000000u | (v >> 8);
        if (i % 7 == 3) source[i] &= 0x80ffffffu;
    }
    for (m = 0; m < 3; m++) for (w = 0; w < 4; w++) for (r = 0; r < 3; r++) for (s = 0; s < 3; s++) {
        /* 範囲の周りに 1 画素しか無い形は、核の半径が 1 の双一次だけ */
        GPOBJ from = 0, image = 0, g = 0, a = 0;
        DWORD st, sum = 2166136261u;
        if (r == 0 && MODES[m] != 6) continue;
        /* 高品質の補間の Clamp は、外の色の混ぜ方が分かっていないので測らない */
        if (WRAPS[w] == 4 && MODES[m] != 4) continue;
        for (i = 0; i < 48 * 40; i++) canvas[i] = 0;
        GdipCreateBitmapFromScan0(24, 16, 96, 0x26200a, (PIXEL_BYTE *)source, &from);
        GdipCreateBitmapFromScan0(48, 40, 192, 0x26200a, (PIXEL_BYTE *)canvas, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipSetInterpolationMode(g, MODES[m]);
        if (WRAPS[w] >= 0) {
            GdipCreateImageAttributes(&a);
            GdipSetImageAttributesWrapMode(a, WRAPS[w], 0x80ff00ff, 0);
        }
        st = GdipDrawImageRectRectI(g, from, 3, 2, SIZES[s][0], SIZES[s][1], RECTS[r][0], RECTS[r][1], RECTS[r][2], RECTS[r][3], 2, a, 0, 0);
        for (i = 0; i < 48 * 40; i++) sum = (sum ^ canvas[i]) * 16777619u;
        say("r "); say_hex((DWORD)(m << 12 | w << 8 | r << 4 | s)); say(" "); say_status(st); say(" "); say_hex(sum); end_line();
        GdipDeleteGraphics(g);
        GdipDisposeImage(image);
        GdipDisposeImage(from);
        if (a) GdipDisposeImageAttributes(a);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
