/*
 * GDI+ の、回した・拡大した・半端に動かした絵の筆での塗り。
 *
 * 一行は: 塗り方、行列の番号、滑らかさ、補間、画素の列。
 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdippaint.h"

IMPORT DWORD WINAPI GdipCreateTexture(GPOBJ image, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ graphics, int mode);
IMPORT DWORD WINAPI GdipCreateMatrix2(REAL a, REAL b, REAL c, REAL d, REAL e, REAL f, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetTextureTransform(GPOBJ brush, GPOBJ matrix);
IMPORT DWORD WINAPI GdipDeleteMatrix(GPOBJ matrix);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ graphics, int unit);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ graphics, REAL scale);
int _fltused = 0;

static const REAL MATRICES[18][6] = {
    {0x3f800000, 0, 0, 0x3f800000, 0x3e800000, 0},                /* 1/4 の移動 */
    {0x3f800000, 0, 0, 0x3f800000, 0, 0x3f000000},                /* 縦 1/2 */
    {0x3f800000, 0, 0, 0x3f800000, 0xbf4ccccd, 0x40133333},       /* -0.8, 2.3 */
    {0x40000000, 0, 0, 0x40000000, 0, 0},                         /* 2 倍 */
    {0x3fc00000, 0, 0, 0x3fc00000, 0x3f800000, 0x40000000},       /* 1.5 倍と移動 */
    {0x3f000000, 0, 0, 0x3f000000, 0, 0},                         /* 半分 */
    {0x40400000, 0, 0, 0x3f800000, 0, 0},                         /* 横 3 倍 */
    {0xbf800000, 0, 0, 0x3f800000, 0, 0},                         /* 横に裏返す */
    {0x3f3504f3, 0x3f3504f3, 0xbf3504f3, 0x3f3504f3, 0, 0},      /* 45 度 */
    {0x3f5db3d7, 0x3f000000, 0xbf000000, 0x3f5db3d7, 0x3f800000, 0x3f800000}, /* 30 度と移動 */
    {0, 0x3f800000, 0xbf800000, 0, 0x40a00000, 0},               /* 90 度 */
    {0x3f800000, 0, 0x3f000000, 0x3f800000, 0, 0},                /* 横のずらし */
    {0x3f800000, 0x3e800000, 0, 0x3f800000, 0, 0},                /* 縦のずらし */
    {0x3fa66666, 0x3eb33333, 0xbe99999a, 0x3f8ccccd, 0x3fb33333, 0xc0266666}, /* 半端な数 */
    {0x3e4ccccd, 0, 0, 0x3e4ccccd, 0, 0},                         /* 0.2 倍 */
    {0x41200000, 0, 0, 0x41200000, 0, 0},                         /* 10 倍 */
    {0x3f800000, 0, 0, 0x3f800000, 0x40400000, 0x40000000},       /* 整数の移動 */
    {0x3f800000, 0, 0, 0x3f800000, 0x3b000000, 0},                /* 1/512 */
};

static void one(int wrap, int m, int mode, int smooth, int unit) {
    GPOBJ image = new_bitmap(4, 3, ARGB), brush = NULL, matrix = NULL;
    int x, y;
    gp_seed = 11;
    for (y = 0; y < 3; y++) {
        for (x = 0; x < 4; x++) {
            GdipBitmapSetPixel(image, x, y, next_random() << 16 | next_random());
        }
    }
    GdipCreateTexture(image, wrap, &brush);
    GdipDisposeImage(image);
    GdipCreateMatrix2(MATRICES[m][0], MATRICES[m][1], MATRICES[m][2], MATRICES[m][3], MATRICES[m][4], MATRICES[m][5], &matrix);
    GdipSetTextureTransform(brush, matrix);
    GdipDeleteMatrix(matrix);
    open_canvas(ARGB, 16, 10, 0);
    GdipSetSmoothingMode(painter, smooth);
    GdipSetInterpolationMode(painter, mode);
    if (unit) {
        GdipSetPageScale(painter, 0x3fc00000);
    }
    say("turn ");
    say_dec((DWORD)wrap);
    say(" ");
    say_dec((DWORD)m);
    say(" ");
    say_dec((DWORD)mode);
    say(" ");
    say_dec((DWORD)smooth);
    say(" ");
    say_dec((DWORD)unit);
    say("=");
    say_status(GdipFillRectangleI(painter, brush, 0, 0, 16, 10));
    say_canvas(0, 1);
    close_canvas();
    GdipDeleteBrush(brush);
}

void entry(void) {
    DWORD token;
    int wrap, m, mode;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (m = 0; m < 18; m++) {
        for (wrap = 0; wrap <= 4; wrap++) {
            one(wrap, m, 0, 0, 0);
        }
    }
    for (mode = 1; mode <= 7; mode++) {
        one(0, 2, mode, 0, 0);
        one(4, 4, mode, 4, 0);
    }
    for (wrap = 0; wrap <= 4; wrap += 2) {
        one(wrap, 9, 0, 4, 0);
        one(wrap, 16, 0, 0, 1);
        one(wrap, 8, 0, 0, 1);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
