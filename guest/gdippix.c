#define OUT_HELD 32768
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetPixelOffsetMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRect(GPOBJ g, GPOBJ image, DWORD x, DWORD y, DWORD w, DWORD h);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
static DWORD art[16], board[256];
static void hex2(DWORD v) { static const char D[] = "0123456789abcdef"; char t[3]; t[0] = D[(v >> 4) & 15]; t[1] = D[v & 15]; t[2] = 0; say(t); }
void entry(void) {
    static const DWORD R[8][4] = {
        {0x40000000, 0x40000000, 0x40800000, 0x40800000}, {0x40000000, 0x40000000, 0x41000000, 0x41000000},
        {0x40000000, 0x40000000, 0x40c00000, 0x40a00000}, {0x3f800000, 0x40400000, 0x41300000, 0x40e00000},
        {0x40200000, 0x40100000, 0x41000000, 0x41000000}, {0x40000000, 0x40000000, 0x40000000, 0x40000000},
        {0x40000000, 0x40000000, 0x40400000, 0x41400000}, {0x40a9999a, 0x40b33333, 0x40800000, 0x40800000}};
    static const int MODES[2] = {5, 3};
    DWORD token = gp_start(), c, o, m, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 16; i++) art[i] = 0xff000000u | ((17 + i * 13) << 16) | ((200 - i * 9) << 8) | (i * 16);
    for (c = 0; c < 8; c++) for (m = 0; m < 2; m++) for (o = 1; o <= 4; o += 3) {
        GPOBJ from = 0, to = 0, g = 0;
        DWORD st;
        for (i = 0; i < 256; i++) board[i] = 0xff000000u;
        GdipCreateBitmapFromScan0(4, 4, 16, 0x26200a, (PIXEL_BYTE *)art, &from);
        GdipCreateBitmapFromScan0(16, 16, 64, 0x26200a, (PIXEL_BYTE *)board, &to);
        GdipGetImageGraphicsContext(to, &g);
        GdipSetInterpolationMode(g, MODES[m]);
        GdipSetPixelOffsetMode(g, (int)o);
        st = GdipDrawImageRect(g, from, R[c][0], R[c][1], R[c][2], R[c][3]);
        say("r "); say_hex(c << 8 | m << 4 | o); say(" "); say_hex(st); say(" ");
        for (i = 0; i < 256; i++) { hex2(board[i] >> 16); if ((i & 15) == 15) say("."); }
        end_line();
        gp_flush();
        GdipDeleteGraphics(g);
        GdipDisposeImage(to);
        GdipDisposeImage(from);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
