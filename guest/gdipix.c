/*
 * 番号の色の絵 (パレットを使う 1・4・8 ビット) を GdipDrawImageRectI で描いた画素を出す。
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
static unsigned char source[24 * 16];
static DWORD canvas[48 * 40], palette[2 + 256];
void entry(void) {
    /* 色の並び、1 行のバイト数、パレットの色の数 */
    static const DWORD FORMS[5][3] = {{0x30803, 24, 256}, {0x30402, 12, 16}, {0x30101, 4, 2}, {0x30803, 24, 40}, {0x30402, 12, 5}};
    static const int MODES[5] = {5, 3, 4, 6, 7};
    static const int SIZES[3][2] = {{24, 16}, {40, 30}, {10, 7}};
    DWORD token; int f, m, z, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    SetLastError(MARK);
    for (i = 0; i < 24 * 16; i++) {
        DWORD v = (DWORD)i * 2654435761u + 0x12345678u;
        source[i] = (unsigned char)(v >> 16);
    }
    for (f = 0; f < 5; f++) for (m = 0; m < 5; m++) for (z = 0; z < 3; z++) {
        GPOBJ from = 0, image = 0, g = 0;
        DWORD st, set, sum = 2166136261u;
        for (i = 0; i < 48 * 40; i++) canvas[i] = 0;
        palette[0] = 1;
        palette[1] = FORMS[f][2];
        for (i = 0; i < (int)FORMS[f][2]; i++) {
            DWORD v = (DWORD)i * 40503u * 65537u + 0x2468aceu;
            palette[2 + i] = 0xff000000u | (v >> 8);
            if (i % 5 == 1) palette[2 + i] &= 0x70ffffffu;
        }
        GdipCreateBitmapFromScan0(24, 16, FORMS[f][1], FORMS[f][0], (PIXEL_BYTE *)source, &from);
        set = GdipSetImagePalette(from, palette);
        GdipCreateBitmapFromScan0(48, 40, 192, 0x26200a, (PIXEL_BYTE *)canvas, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipSetInterpolationMode(g, MODES[m]);
        st = GdipDrawImageRectI(g, from, 2, 2, SIZES[z][0], SIZES[z][1]);
        for (i = 0; i < 48 * 40; i++) sum = (sum ^ canvas[i]) * 16777619u;
        say("r "); say_hex((DWORD)(f << 8 | m << 4 | z)); say(" "); say_status(set); say(" "); say_status(st); say(" "); say_hex(sum);
        say(" "); say_hex(canvas[2 * 48 + 2]); say(" "); say_hex(canvas[5 * 48 + 9]); end_line();
        GdipDeleteGraphics(g);
        GdipDisposeImage(image);
        GdipDisposeImage(from);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
