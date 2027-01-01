#define OUT_HELD 65536
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipImageRotateFlip(GPOBJ image, int type);
IMPORT DWORD WINAPI GdipBitmapSetResolution(GPOBJ image, DWORD x, DWORD y);
IMPORT DWORD WINAPI GdipGetImageWidth(GPOBJ image, DWORD *v);
IMPORT DWORD WINAPI GdipGetImageHeight(GPOBJ image, DWORD *v);
IMPORT DWORD WINAPI GdipGetImageHorizontalResolution(GPOBJ image, DWORD *v);
IMPORT DWORD WINAPI GdipGetImageVerticalResolution(GPOBJ image, DWORD *v);
static PIXEL_BYTE user[512];
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, DWORD *v);
static const DWORD KIND[10] = {0x0026200a, 0x00021808, 0x00022009, 0x00030803, 0x00030101, 0x00021005, 0x00030402, 0x0010300c, 0x0034400d, 0x000e200b};
static DWORD hash(const PIXEL_BYTE *p, int n) { DWORD s = 2166136261u; int i; for (i = 0; i < n; i++) s = (s ^ p[i]) * 16777619u; return s; }
static void report(GPOBJ image, DWORD format, PIXEL_BYTE *own) {
    DWORD w = 0, h = 0, rx = 0, ry = 0, st;
    BITMAPDATA data;
    int i;
    GdipGetImageWidth(image, &w);
    GdipGetImageHeight(image, &h);
    GdipGetImageHorizontalResolution(image, &rx);
    GdipGetImageVerticalResolution(image, &ry);
    { DWORD flags = 0; GdipGetImageFlags(image, &flags); say(" g "); say_hex(flags); }
    say(" "); say_hex(w); say(" "); say_hex(h); say(" "); say_hex(rx); say(" "); say_hex(ry);
    st = GdipBitmapLockBits(image, NULL, 1, format, &data);
    say(" "); say_hex(st);
    if (!st) {
        int bits = (format >> 8) & 0xff;
        int row = (int)(w * bits + 7) / 8;
        say(" "); say_hex(data.stride); say(" "); say_hex(data.scan0 == own ? 1 : 0); say(" ");
        for (i = 0; i < (int)h; i++) say_bytes(data.scan0 + i * data.stride, row);
        GdipBitmapUnlockBits(image, &data);
    }
}
void entry(void) {
    DWORD token = gp_start();
    int k, t, o, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (k = 0; k < 10; k++) for (o = 0; o < 2; o++) for (t = 0; t < 8; t++) {
        DWORD format = KIND[k], st;
        GPOBJ image = 0, copy = 0;
        BITMAPDATA data;
        int bits = (format >> 8) & 0xff, row = (5 * bits + 7) / 8, stride = ((5 * bits + 31) / 32) * 4 + 4;
        for (i = 0; i < 512; i++) user[i] = (PIXEL_BYTE)(i * 37 + 11 + k);
        st = GdipCreateBitmapFromScan0(5, 3, o ? stride : 0, format, o ? user : NULL, &image);
        if (!o && !st && !GdipBitmapLockBits(image, NULL, 2, format, &data)) {
            int y;
            for (y = 0; y < 3; y++) for (i = 0; i < row; i++) data.scan0[y * data.stride + i] = (PIXEL_BYTE)((y * 16 + i) * 37 + 11 + k);
            GdipBitmapUnlockBits(image, &data);
        }
        GdipBitmapSetResolution(image, 0x42c00000, 0x42900000);
        if (t & 1) GdipCloneImage(image, &copy);
        say("f "); say_hex(k << 8 | o << 4 | t); say(" "); say_hex(st);
        st = GdipImageRotateFlip(image, t);
        say(" "); say_hex(st);
        report(image, format, o ? user : NULL);
        if (copy) { say(" c"); report(copy, format, o ? user : NULL); GdipDisposeImage(copy); }
        say(" u "); say_hex(hash(user, 512));
        end_line();
        GdipDisposeImage(image);
    }
    {
        GPOBJ image = new_bitmap(5, 3, ARGB);
        say("n "); say_hex(GdipImageRotateFlip(0, 0)); say(" "); say_hex(GdipImageRotateFlip(image, 8)); say(" "); say_hex(GdipImageRotateFlip(image, -1));
        say(" "); say_hex(GdipImageRotateFlip(image, 1)); end_line();
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
