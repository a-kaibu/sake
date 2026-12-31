/*
 * 解像度の違う絵の描く先の端が画素の境にごく近い形と、負の位置と、合成なしの上書きの画素を出す。
 */
#include "gdiplus.h"
#include "gdipfam.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageI(GPOBJ g, GPOBJ image, int x, int y);
IMPORT DWORD WINAPI GdipSetCompositingMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipCreateBitmapFromStream(void *stream, GPOBJ *image);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
IMPORT DWORD WINAPI GdipGetImageHorizontalResolution(GPOBJ image, DWORD *value);
IMPORT DWORD WINAPI GdipGetImageVerticalResolution(GPOBJ image, DWORD *value);
IMPORT long WINAPI CreateStreamOnHGlobal(void *memory, DWORD delete_on_release, void **stream);
IMPORT void *WINAPI GlobalAlloc(unsigned flags, DWORD size);
IMPORT void *WINAPI GlobalLock(void *memory);
IMPORT BOOL WINAPI GlobalUnlock(void *memory);
static DWORD px[96 * 64];
static void p32(unsigned char *at, DWORD v) { at[0] = v; at[1] = v >> 8; at[2] = v >> 16; at[3] = v >> 24; }
static GPOBJ load(int w, int h, DWORD wppm, DWORD hppm) {
    DWORD size = 54 + (DWORD)(w * h) * 4;
    void *block = GlobalAlloc(2, size), *stream = 0;
    unsigned char *to = GlobalLock(block);
    GPOBJ image = 0;
    int i, x, y;
    for (i = 0; i < 54; i++) to[i] = 0;
    to[0] = 'B'; to[1] = 'M';
    p32(to + 2, size); p32(to + 10, 54); p32(to + 14, 40); p32(to + 18, (DWORD)w); p32(to + 22, (DWORD)h);
    to[26] = 1; to[28] = 32; p32(to + 38, wppm); p32(to + 42, hppm);
    for (y = 0; y < h; y++) for (x = 0; x < w; x++)
        p32(to + 54 + ((h - 1 - y) * w + x) * 4, 0x00010100u * (DWORD)((x * 53 + y * 97) & 255) | (DWORD)((x * 29 + y * 151) & 255));
    GlobalUnlock(block);
    CreateStreamOnHGlobal(block, 1, &stream);
    GdipCreateBitmapFromStream(stream, &image);
    return image;
}
static const short CASES[54][8] = {
    {21, 7, 13228, 13227, 0, 11, 0, 0},
    {22, 4, 27672, 9886, 11, 1, 0, 0},
    {10, 6, 2223, 3526, 11, 8, 0, 0},
    {12, 14, 11248, 13172, 11, 3, 0, 0},
    {23, 15, 7242, 7890, 3, 3, 0, 0},
    {14, 15, 4810, 13208, 3, 2, 0, 0},
    {39, 7, 10520, 13160, 11, 3, 0, 0},
    {22, 3, 27694, 17128, 11, 5, 0, 0},
    {28, 4, 7559, 7451, 3, 7, 0, 0},
    {13, 9, 24493, 8491, 0, 3, 0, 0},
    {27, 5, 14575, 18891, 0, 9, 0, 0},
    {10, 6, 4703, 4206, 3, 3, 0, 0},
    {20, 16, 18881, 20134, 11, 0, 0, 0},
    {10, 5, 18890, 5348, 3, 5, 0, 0},
    {36, 11, 7157, 11767, 3, 10, 0, 0},
    {37, 9, 5378, 2834, 3, 0, 0, 0},
    {40, 7, 7559, 17474, 0, 4, 0, 0},
    {20, 6, 3023, 17815, 0, 9, 0, 0},
    {18, 14, 13602, 5878, 11, 0, 0, 0},
    {14, 12, 26162, 17543, 3, 10, 0, 0},
    {19, 16, 23908, 8915, 11, 0, 0, 0},
    {34, 13, 3473, 12280, 3, 3, 0, 0},
    {13, 5, 16332, 17515, 0, 9, 0, 0},
    {15, 7, 28307, 3382, 0, 1, 0, 0},
    {40, 12, 25196, 7559, -2, 1, 0, 0},
    {15, 11, 16664, 20762, -1, -5, 0, 0},
    {23, 6, 8683, 11299, 2, 1, 0, 0},
    {26, 15, 6685, 28337, -18, -10, 0, 0},
    {17, 10, 16045, 12582, 2, -5, 5, 0},
    {15, 6, 13685, 11182, -19, -11, 0, 0},
    {34, 4, 21411, 7552, -2, -8, 0, 0},
    {7, 8, 5697, 2015, -21, -11, 0, 0},
    {39, 7, 2680, 8818, -28, -3, 0, 0},
    {39, 6, 18207, 4533, -5, -5, 5, 0},
    {5, 7, 4711, 8795, -20, -3, 0, 0},
    {10, 10, 16869, 18889, -30, 1, 0, 0},
    {22, 7, 20766, 13201, 3, -11, 0, 0},
    {22, 10, 19402, 18688, -27, -12, 0, 0},
    {6, 11, 11330, 3464, -18, 2, 5, 0},
    {15, 11, 18850, 20719, -15, -3, 0, 0},
    {28, 10, 21164, 9448, -29, 0, 0, 0},
    {25, 3, 3782, 5661, -1, -7, 0, 0},
    {32, 14, 10070, 7549, -2, -3, 0, 0},
    {5, 7, 17055, 13222, -18, -4, 5, 0},
    {35, 15, 10115, 28336, 8, 3, 0, 1},
    {37, 13, 19977, 24566, 3, 11, 0, 1},
    {15, 6, 13685, 11182, 5, 0, 0, 1},
    {9, 12, 16931, 2833, 0, 0, 0, 1},
    {14, 12, 15936, 5665, 1, 0, 5, 1},
    {22, 7, 20766, 13201, 0, 11, 0, 1},
    {5, 15, 2502, 14165, 0, 0, 0, 1},
    {15, 13, 28322, 24546, 11, 0, 0, 1},
    {5, 7, 17055, 13222, 2, 11, 0, 1},
    {19, 12, 7979, 15116, 3, 11, 5, 1},
};
void entry(void) {
    DWORD token; int k, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    SetLastError(MARK);
    for (k = 0; k < 54; k++) {
        const short *c = CASES[k];
        GPOBJ image = load(c[0], c[1], c[2], c[3]), canvas = 0, g = 0;
        DWORD st;
        for (i = 0; i < 96 * 64; i++) px[i] = c[7] ? 0x80402010u : 0;
        GdipCreateBitmapFromScan0(96, 64, 384, 0x26200a, (PIXEL_BYTE *)px, &canvas);
        GdipGetImageGraphicsContext(canvas, &g);
        if (c[6]) GdipSetInterpolationMode(g, c[6]);
        if (c[7]) GdipSetCompositingMode(g, 1);
        st = GdipDrawImageI(g, image, c[4], c[5]);
        GdipDeleteGraphics(g);
        GdipDisposeImage(canvas);
        GdipDisposeImage(image);
        say("r "); say_hex((DWORD)k); say(" "); say_status(st); end_line();
        for (i = 0; i < 96 * 64; i++) if (px[i] != (c[7] ? 0x80402010u : 0)) { say("p "); say_hex((DWORD)i); say(" "); say_hex(px[i]); end_line(); }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
