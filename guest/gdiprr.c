#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
// GdipDrawImageRectRect・I の元の範囲。8 画素の絵の一部を伸び縮みさせて、行か列の画素を出す。
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRectRectI(GPOBJ g, GPOBJ image, int dx, int dy, int dw, int dh, int sx, int sy, int sw, int sh, int unit, GPOBJ attributes, void *callback, void *data);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipDrawImageRectRect(GPOBJ g, GPOBJ image, REAL dx, REAL dy, REAL dw, REAL dh, REAL sx, REAL sy, REAL sw, REAL sh, int unit, GPOBJ attributes, void *callback, void *data);

static DWORD source[64], canvas[64 * 4];

// 8 画素の絵の一部 (sx, sw) を幅 dw に描き、行の画素を出す。
static void one(int mode, int sx, int sw, int dx, int dw, int down) {
    GPOBJ from = 0, image = 0, g = 0;
    int i; DWORD status;
    for (i = 0; i < 64; i++) source[i] = 0xff000000u | (DWORD)(i * 31 + 10);
    for (i = 0; i < 64 * 4; i++) canvas[i] = 0xff000000u;
    GdipCreateBitmapFromScan0(down ? 1 : 8, down ? 8 : 1, down ? 4 : 32, 0x26200a, (PIXEL_BYTE *)source, &from);
    GdipCreateBitmapFromScan0(down ? 4 : 64, down ? 64 : 4, down ? 16 : 256, 0x26200a, (PIXEL_BYTE *)canvas, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipSetInterpolationMode(g, mode);
    if (down) status = GdipDrawImageRectRectI(g, from, 0, dx, 1, dw, 0, sx, 1, sw, 2, 0, 0, 0);
    else status = GdipDrawImageRectRectI(g, from, dx, 0, dw, 1, sx, 0, sw, 1, 2, 0, 0, 0);
    say_hex((DWORD)(mode << 8 | down)); say(" "); say_hex((DWORD)sx); say(" "); say_hex((DWORD)sw); say(" "); say_hex((DWORD)dx); say(" "); say_hex((DWORD)dw); say(" "); say_status(status);
    for (i = 0; i < 20; i++) { say(" "); say_hex(canvas[down ? i * 4 : i] & 255); }
    end_line();
    GdipDeleteGraphics(g);
    GdipDisposeImage(image);
    GdipDisposeImage(from);
}

// 縦横に範囲を取って 64×4 の絵に描き、画素の全体のハッシュを出す。
static void part(int index, int mode, int sx, int sy, int sw, int sh, int dw, int dh, int real) {
    GPOBJ from = 0, image = 0, g = 0;
    DWORD sum = 2166136261u, status;
    int i;
    for (i = 0; i < 64; i++) source[i] = 0x80000000u | (DWORD)i * 0x03050709u;
    for (i = 0; i < 64 * 4; i++) canvas[i] = 0xff000000u;
    GdipCreateBitmapFromScan0(8, 8, 32, 0x26200a, (PIXEL_BYTE *)source, &from);
    GdipCreateBitmapFromScan0(16, 16, 64, 0x26200a, (PIXEL_BYTE *)canvas, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipSetInterpolationMode(g, mode);
    if (real) status = GdipDrawImageRectRect(g, from, 0x40000000, 0x3f800000, 0x41200000, 0x41100000, 0x3f800000, 0x40000000, 0x40a00000, 0x40800000, 2, 0, 0, 0);
    else status = GdipDrawImageRectRectI(g, from, 1, 2, dw, dh, sx, sy, sw, sh, 2, 0, 0, 0);
    for (i = 0; i < 64 * 4; i++) sum = (sum ^ canvas[i]) * 16777619u;
    say("p "); say_hex((DWORD)index); say(" "); say_status(status); say(" "); say_hex(sum); end_line();
    GdipDeleteGraphics(g);
    GdipDisposeImage(image);
    GdipDisposeImage(from);
}

void entry(void) {
    DWORD token; int m, a, b, c, d, w;
    static const int SX[7] = {0, 1, 2, 5, -2, 6, 3};
    static const int SW[5] = {2, 3, 4, 8, 10};
    static const int DW[4] = {3, 4, 12, 13};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (m = 3; m <= 5; m += 2)
        for (a = 0; a < 7; a++) for (b = 0; b < 5; b++) for (c = 0; c < 4; c++)
            for (d = 0; d < 2; d++) one(m, SX[a], SW[b], d * 3, DW[c], 0);
    for (m = 3; m <= 5; m += 2)
        for (a = 0; a < 7; a++) for (c = 0; c < 4; c++) one(m, SX[a], 4, 1, DW[c], 1);
    for (w = 0; w < 4; w++)
        for (m = 3; m <= 5; m += 2) {
            static const int PARTS[6][4] = {{0, 0, 8, 8}, {2, 1, 4, 5}, {-2, -1, 6, 7}, {5, 6, 8, 8}, {3, 3, 1, 1}, {1, 2, 5, 3}};
            for (a = 0; a < 6; a++) part(w << 8 | m << 4 | a, m, PARTS[a][0], PARTS[a][1], PARTS[a][2], PARTS[a][3], w == 0 ? 8 : w == 1 ? 13 : w == 2 ? 3 : 0, w == 0 ? 8 : w == 1 ? 11 : 9, 0);
        }
    part(0x900, 3, 0, 0, 0, 0, 0, 0, 1);
    part(0x901, 5, 0, 0, 0, 0, 0, 0, 1);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
