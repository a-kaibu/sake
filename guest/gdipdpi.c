/*
 * ファイルから読んだ絵を大きさを指定せずに描くときの画素を、画面の 96 DPI と同じに扱う解像度 (BMP の 1 m の画素の数) と
 * 補間の種類を変えて出す。
 */
#include "gdiplus.h"
#include "gdipfam.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageI(GPOBJ g, GPOBJ image, int x, int y);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipCreateBitmapFromStream(void *stream, GPOBJ *image);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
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
void entry(void) {
    static const DWORD PPM[5] = {0, 3778, 3779, 3780, 3781};
    static const int MODES[6] = {0, 3, 4, 5, 6, 7};
    DWORD token; int k, m, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    SetLastError(MARK);
    for (k = 0; k < 5; k++) for (m = 0; m < 6; m++) {
        GPOBJ image = load(29, 7, PPM[k], PPM[k]), canvas = 0, g = 0;
        DWORD st, sum = 2166136261u;
        for (i = 0; i < 40 * 12; i++) px[i] = 0x80336699u;
        GdipCreateBitmapFromScan0(40, 12, 160, 0x26200a, (PIXEL_BYTE *)px, &canvas);
        GdipGetImageGraphicsContext(canvas, &g);
        GdipSetInterpolationMode(g, MODES[m]);
        st = GdipDrawImageI(g, image, 3, 2);
        GdipDeleteGraphics(g);
        GdipDisposeImage(canvas);
        GdipDisposeImage(image);
        for (i = 0; i < 40 * 12; i++) sum = (sum ^ px[i]) * 16777619u;
        say("r "); say_hex(PPM[k]); say(" "); say_hex((DWORD)MODES[m]); say(" "); say_status(st); say(" "); say_hex(sum);
        say(" "); say_hex(px[2 * 40 + 3]); say(" "); say_hex(px[8 * 40 + 31]); say(" "); say_hex(px[9 * 40 + 32]); end_line();
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
