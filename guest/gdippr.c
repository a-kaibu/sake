#define OUT_HELD 32768
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetPixelOffsetMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRect(GPOBJ g, GPOBJ image, DWORD x, DWORD y, DWORD w, DWORD h);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
IMPORT DWORD WINAPI GdipDrawImagePointRect(GPOBJ g, GPOBJ image, DWORD x, DWORD y, DWORD sx, DWORD sy, DWORD sw, DWORD sh, int unit);
IMPORT DWORD WINAPI GdipBitmapSetResolution(GPOBJ image, DWORD x, DWORD y);
static DWORD art[64], board[256];
static void hex2(DWORD v) { static const char D[] = "0123456789abcdef"; char t[3]; t[0] = D[(v >> 4) & 15]; t[1] = D[v & 15]; t[2] = 0; say(t); }
void entry(void) {
    static const DWORD R[11][7] = {
        {0x40000000, 0x40000000, 0, 0, 0x41000000, 0x41000000, 2},
        {0x3f800000, 0x40400000, 0x40000000, 0x3f800000, 0x40800000, 0x40a00000, 2},
        {0x40200000, 0x40100000, 0x3f800000, 0x3f800000, 0x40800000, 0x40800000, 2},
        {0x40000000, 0x40000000, 0, 0, 0x40800000, 0x40800000, 0},
        {0x40000000, 0x40000000, 0, 0, 0x40800000, 0x40800000, 1},
        {0x40000000, 0x40000000, 0, 0, 0x40400000, 0x40400000, 3},
        {0x40000000, 0x40000000, 0, 0, 0x40800000, 0x40800000, 7},
        {0x40000000, 0x40000000, 0x40c00000, 0x40c00000, 0x40800000, 0x40800000, 2},
        {0x40000000, 0x40000000, 0xc0000000, 0xc0000000, 0x40800000, 0x40800000, 2},
        {0x40000000, 0x40000000, 0x40800000, 0x40800000, 0xc0800000, 0xc0800000, 2},
        {0xbf800000, 0xbf800000, 0, 0, 0x40800000, 0x40800000, 2}};
    DWORD token = gp_start(), c, m, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 64; i++) art[i] = 0xff000000u | ((17 + i * 3) << 16) | ((200 - i * 2) << 8) | (i * 4);
    for (c = 0; c < 11; c++) for (m = 0; m < 1; m++) {
        GPOBJ from = 0, to = 0, g = 0;
        DWORD st;
        for (i = 0; i < 256; i++) board[i] = 0xff000000u;
        GdipCreateBitmapFromScan0(8, 8, 32, 0x26200a, (PIXEL_BYTE *)art, &from);
        if (m) GdipBitmapSetResolution(from, 0x42900000, 0x42900000);
        GdipCreateBitmapFromScan0(16, 16, 64, 0x26200a, (PIXEL_BYTE *)board, &to);
        GdipGetImageGraphicsContext(to, &g);
        st = GdipDrawImagePointRect(g, from, R[c][0], R[c][1], R[c][2], R[c][3], R[c][4], R[c][5], (int)R[c][6]);
        say("r "); say_hex(c << 4 | m); say(" "); say_hex(st); say(" ");
        for (i = 0; i < 256; i++) { hex2(board[i] >> 16); if ((i & 15) == 15) say("."); }
        end_line();
        gp_flush();
        GdipDeleteGraphics(g);
        GdipDisposeImage(to);
        GdipDisposeImage(from);
    }
    say("n "); say_hex(GdipDrawImagePointRect(0, 0, 0, 0, 0, 0, 0, 0, 2)); end_line();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
