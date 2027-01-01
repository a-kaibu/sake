#define OUT_HELD 32768
#include "gdiplus.h"
typedef unsigned char PIXEL_BYTE_T;
IMPORT DWORD WINAPI GdipCreatePath(int fill, GPOBJ *path);
IMPORT DWORD WINAPI GdipDeletePath(GPOBJ path);
IMPORT DWORD WINAPI GdipAddPathCurve2(GPOBJ path, const DWORD *pts, int n, DWORD tension);
IMPORT DWORD WINAPI GdipAddPathCurve3(GPOBJ path, const DWORD *pts, int n, int off, int segs, DWORD tension);
IMPORT DWORD WINAPI GdipAddPathClosedCurve2(GPOBJ path, const DWORD *pts, int n, DWORD tension);
IMPORT DWORD WINAPI GdipGetPointCount(GPOBJ path, int *n);
IMPORT DWORD WINAPI GdipGetPathPoints(GPOBJ path, DWORD *pts, int n);
IMPORT DWORD WINAPI GdipGetPathTypes(GPOBJ path, PIXEL_BYTE_T *types, int n);
static DWORD P[8][2] = {{0x3f9df3b6, 0x40133333}, {0x41234567, 0x40c90fdb}, {0x41a12345, 0x3fb33333}, {0x41c80000, 0x41a80000}, {0x40e00000, 0x41f33333}, {0x42480000, 0x42c80000}, {0x447a0000, 0xc2480000}, {0x3dcccccd, 0x3e4ccccd}};
static DWORD TN[4] = {0x3f000000, 0, 0x3f800000, 0x40155555};
static void dump(GPOBJ path, DWORD id, DWORD st) {
    DWORD out_pts[128]; PIXEL_BYTE_T types[64]; int n = -1, i;
    GdipGetPointCount(path, &n);
    say("r "); say_hex(id); say(" "); say_hex(st); say(" "); say_hex((DWORD)n);
    if (n > 0 && n <= 64) {
        GdipGetPathPoints(path, out_pts, n); GdipGetPathTypes(path, types, n);
        for (i = 0; i < n; i++) { say(" "); say_hex(types[i]); say(" "); say_hex(out_pts[2 * i]); say(" "); say_hex(out_pts[2 * i + 1]); }
    }
    end_line(); gp_flush();
}
void entry(void) {
    DWORD token = gp_start(), c, t;
    GPOBJ path = 0;
    static const int N[6] = {1, 2, 3, 4, 8, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (c = 0; c < 6; c++) for (t = 0; t < 4; t++) {
        DWORD st;
        GdipCreatePath(0, &path);
        st = GdipAddPathCurve2(path, &P[0][0], N[c], TN[t]);
        dump(path, c << 8 | t << 4, st);
        GdipDeletePath(path);
        GdipCreatePath(0, &path);
        st = GdipAddPathClosedCurve2(path, &P[0][0], N[c], TN[t]);
        dump(path, c << 8 | t << 4 | 1, st);
        GdipDeletePath(path);
    }
    { static const int OS[10][2] = {{0, 1}, {0, 7}, {1, 3}, {6, 1}, {7, 1}, {0, 8}, {-1, 2}, {0, 0}, {2, 6}, {5, 2}};
      for (c = 0; c < 10; c++) {
        DWORD st;
        GdipCreatePath(0, &path);
        st = GdipAddPathCurve3(path, &P[0][0], 8, OS[c][0], OS[c][1], TN[0]);
        dump(path, 0x1000 | c, st);
        GdipDeletePath(path);
    } }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
