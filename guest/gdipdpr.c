/*
 * 画面と違う解像度の読み込んだ絵を大きさを指定せずに描くときの画素を出す (前半)。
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
static const short CASES[60][8] = {
    {21, 3, 3779, 3779, 6, 5, 5, 0},
    {35, 2, 2835, 2835, 5, 4, 5, 0},
    {28, 7, 2643, 6414, 1, 1, 0, 0},
    {5, 2, 900, 6675, 3, 5, 0, 0},
    {3, 9, 3778, 3778, 2, 2, 5, 0},
    {8, 10, 4000, 4000, 4, 4, 0, 0},
    {13, 6, 7733, 2414, 1, 4, 0, 0},
    {22, 4, 1362, 5402, 7, 5, 0, 0},
    {16, 3, 3782, 3782, 3, 0, 0, 0},
    {32, 6, 3000, 3000, 7, 2, 5, 0},
    {27, 3, 5905, 5354, 5, 1, 5, 0},
    {24, 9, 1394, 7595, 9, 2, 5, 0},
    {6, 5, 3779, 3779, 7, 5, 5, 0},
    {20, 11, 1890, 3937, 9, 5, 0, 0},
    {23, 1, 3276, 6904, 7, 2, 5, 0},
    {27, 4, 1960, 3928, 4, 1, 5, 0},
    {29, 7, 3780, 3780, 8, 2, 0, 0},
    {36, 5, 2000, 2835, 6, 2, 5, 0},
    {12, 3, 3811, 1998, 3, 5, 0, 0},
    {28, 3, 1511, 3093, 4, 2, 0, 0},
    {21, 3, 3779, 3779, 8, 4, 0, 0},
    {36, 7, 2000, 2000, 6, 3, 0, 0},
    {26, 1, 3610, 5509, 3, 0, 5, 0},
    {11, 10, 900, 6543, 0, 0, 0, 0},
    {40, 1, 3782, 3782, 1, 1, 0, 0},
    {17, 6, 1890, 1890, 9, 2, 5, 0},
    {32, 8, 4454, 2603, 7, 3, 5, 0},
    {12, 12, 900, 7569, 4, 3, 0, 0},
    {34, 6, 3782, 3782, 2, 5, 0, 0},
    {34, 5, 5669, 3937, 1, 5, 0, 0},
    {23, 4, 8282, 6018, 8, 4, 0, 0},
    {16, 10, 2234, 5182, 3, 1, 0, 0},
    {2, 1, 3781, 3781, 4, 3, 5, 0},
    {39, 6, 7559, 3937, 7, 5, 5, 0},
    {7, 4, 4666, 3574, 7, 1, 0, 0},
    {7, 1, 1553, 8450, 7, 5, 0, 0},
    {13, 8, 3781, 3781, 2, 3, 5, 0},
    {26, 8, 3937, 2835, 6, 5, 5, 0},
    {9, 1, 5712, 8506, 2, 4, 0, 0},
    {37, 10, 7799, 3177, 7, 5, 5, 0},
    {7, 9, 3780, 3780, 2, 3, 0, 0},
    {14, 1, 5669, 2835, 4, 1, 0, 0},
    {21, 5, 8733, 2973, 8, 3, 5, 0},
    {34, 8, 7147, 8675, 9, 4, 0, 0},
    {2, 8, 3779, 3779, 2, 4, 0, 0},
    {10, 3, 3000, 3000, 2, 3, 0, 0},
    {21, 11, 6450, 5852, 8, 4, 0, 0},
    {4, 9, 1074, 4168, 0, 1, 0, 0},
    {5, 8, 3782, 3782, 5, 4, 0, 0},
    {13, 12, 11811, 3780, 4, 3, 0, 0},
    {16, 12, 6483, 3559, 8, 2, 0, 0},
    {6, 7, 900, 4488, 1, 3, 5, 0},
    {20, 2, 3781, 3781, 2, 5, 5, 0},
    {9, 8, 3937, 3780, 3, 5, 0, 0},
    {11, 11, 7686, 5435, 3, 1, 0, 0},
    {7, 6, 900, 4509, 6, 1, 0, 0},
    {30, 8, 3781, 3781, 0, 3, 0, 0},
    {19, 9, 4724, 4724, 1, 0, 5, 0},
    {18, 1, 8091, 2961, 2, 2, 0, 0},
    {33, 7, 2903, 6574, 2, 4, 0, 0},
};
void entry(void) {
    DWORD token; int k, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    SetLastError(MARK);
    for (k = 0; k < 60; k++) {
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
