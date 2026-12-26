/*
 * GDI+ の拡大と移動の下の線を確かめる。倍率と移動とペンの太さと単位と縁の滑らかさと長さの単位を変えて、
 * 線の塗った画素の値を行ごとに出す。一本で回すには命令が多いので、倍率を二つずつ FIRST_SCALE から受けるゲストに分ける。
 */
#define OUT_HELD 32768
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePen(GPOBJ pen);
IMPORT DWORD WINAPI GdipDrawLineI(GPOBJ g, GPOBJ pen, int x0, int y0, int x1, int y1);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int unit);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, REAL scale);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipResetWorldTransform(GPOBJ g);
static DWORD pixels[1024];
static GPOBJ g, image;
void entry(void) {
    DWORD token = gp_start();
    static const int LINES[8][4] = {{0, 0, 6, 5}, {6, 5, 0, 0}, {0, 3, 7, 3}, {3, 0, 3, 7}, {1, 1, 7, 7}, {0, 6, 7, 0}, {2, 0, 4, 7}, {1, 5, 6, 4}};
    /* 倍率 (2, 3, 1.5, 0.5) と移動 */
    static const DWORD SCALES[4] = {0x40000000, 0x40400000, 0x3fc00000, 0x3f000000};
    static const DWORD SHIFTS[3][2] = {{0, 0}, {0x3fc00000, 0x40800000}, {0xc0000000, 0x3f000000}};
    static const DWORD WIDTHS[3] = {0x3f800000, 0x40000000, 0x3f000000};
    DWORD s, t, w, u, m, n;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(32, 32, 128, 0x26200a, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
    for (s = FIRST_SCALE; s < FIRST_SCALE + 2; s++) for (t = 0; t < 3; t++) for (w = 0; w < 3; w++) for (u = 0; u < 3; u++) for (m = 0; m < 2; m++) {
        GPOBJ pen = 0;
        DWORD sum = 2166136261u;
        /* ペンの単位はワールドと画素とミリメートル */
        GdipCreatePen1(0xffffffff, (REAL)WIDTHS[w], u == 0 ? 0 : u == 1 ? 2 : 6, &pen);
        GdipSetSmoothingMode(g, m == 0 ? 3 : 4);
        say("line"); say(" "); say_hex(s << 16 | t << 12 | w << 8 | u << 4 | m);
        for (n = 0; n < 8; n++) {
            int i, x, y;
            DWORD st;
            for (i = 0; i < 1024; i++) pixels[i] = 0;
            GdipResetWorldTransform(g);
            GdipTranslateWorldTransform(g, (REAL)SHIFTS[t][0], (REAL)SHIFTS[t][1], 0);
            GdipScaleWorldTransform(g, (REAL)SCALES[s], (REAL)SCALES[s], 0);
            st = GdipDrawLineI(g, pen, LINES[n][0], LINES[n][1], LINES[n][2], LINES[n][3]);
            sum = (sum ^ st) * 16777619u;
            for (y = 0; y < 32; y++) for (x = 0; x < 32; x++) sum = (sum ^ pixels[y * 32 + x]) * 16777619u;
            say(" "); say_hex(sum);
        }
        end_line();
        GdipDeletePen(pen);
    }
#if FIRST_SCALE == 2
    /* ミリメートルの単位の下の拡大 */
    GdipSetPageUnit(g, 6);
    GdipSetPageScale(g, 0x3f800000);
    for (w = 0; w < 3; w++) {
        GPOBJ pen = 0;
        int i, y, x;
        GdipCreatePen1(0xffffffff, (REAL)WIDTHS[w], 0, &pen);
        GdipSetSmoothingMode(g, 4);
        for (i = 0; i < 1024; i++) pixels[i] = 0;
        GdipResetWorldTransform(g);
        GdipScaleWorldTransform(g, 0x3fc00000, 0x3fc00000, 0);
        say("mm "); say_status(GdipDrawLineI(g, pen, 0, 0, 4, 3));
        for (y = 0; y < 32; y++) { DWORD sum = 0; for (x = 0; x < 32; x++) sum = sum * 31 + pixels[y * 32 + x]; say(" "); say_hex(sum); }
        end_line();
        GdipDeletePen(pen);
    }
#endif
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
