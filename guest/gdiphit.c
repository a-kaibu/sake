/* GdipIsVisiblePoint(I)/Rect(I)、GdipGetNearestColor、GdipResetPageTransform。 */
#include "gdiplus.h"
#include "gdipbmp.h"
int _fltused;
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *g);
IMPORT DWORD WINAPI GdipResetWorldTransform(GPOBJ g);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipIsVisiblePoint(GPOBJ g, float x, float y, int *out);
IMPORT DWORD WINAPI GdipIsVisiblePointI(GPOBJ g, int x, int y, int *out);
IMPORT DWORD WINAPI GdipIsVisibleRect(GPOBJ g, float x, float y, float w, float h, int *out);
IMPORT DWORD WINAPI GdipIsVisibleRectI(GPOBJ g, int x, int y, int w, int h, int *out);
IMPORT DWORD WINAPI GdipGetNearestColor(GPOBJ g, DWORD *argb);
IMPORT DWORD WINAPI GdipResetPageTransform(GPOBJ g);
IMPORT DWORD WINAPI GdipGetPageUnit(GPOBJ g, int *unit);
IMPORT DWORD WINAPI GdipGetPageScale(GPOBJ g, float *scale);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int unit);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, float scale);
IMPORT DWORD WINAPI GdipSetClipRect(GPOBJ g, float x, float y, float w, float h, int mode);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, float x, float y, int order);
IMPORT DWORD WINAPI GdipRotateWorldTransform(GPOBJ g, float a, int order);
IMPORT DWORD WINAPI GdipSetPixelOffsetMode(GPOBJ g, int mode);

static const float AT[] = {-10, -1, -0.75f, -0.5f, -0.25f, 0, 0.25f, 0.5f, 1, 4.5f, 5, 14.4f, 14.5f, 14.75f, 15, 15.25f, 19, 19.4f, 19.5f, 19.75f, 20, 30};
#define ATS ((int)(sizeof AT / sizeof *AT))

static void points(const char *name, GPOBJ g) {
    int i;
    say(name); say(" x ");
    for (i = 0; i < ATS; i++) { int v = 7; DWORD s = GdipIsVisiblePoint(g, AT[i], 7, &v); say_dec(s); say_dec(v); say(","); }
    end_line(); say(name); say(" y ");
    for (i = 0; i < ATS; i++) { int v = 7; DWORD s = GdipIsVisiblePoint(g, 7, AT[i], &v); say_dec(s); say_dec(v); say(","); }
    end_line(); say(name); say(" i ");
    for (i = -2; i < 24; i++) { int v = 7; DWORD s = GdipIsVisiblePointI(g, i, 7, &v); say_dec(s); say_dec(v); say(","); }
    end_line(); say(name); say(" r ");
    for (i = 0; i < ATS; i++) { int v = 7, w = 7; GdipIsVisibleRect(g, AT[i], 7, 1, 1, &v); GdipIsVisibleRect(g, AT[i] - 2, 7, 2, 1, &w); say_dec(v); say_dec(w); say(","); }
    end_line(); say(name); say(" e ");
    { int v = 7; say_status(GdipIsVisibleRect(g, 5, 5, 0, 0, &v)); say_dec(v); v = 7; say(" "); say_status(GdipIsVisibleRect(g, 5, 5, -3, -3, &v)); say_dec(v); v = 7; say(" "); say_status(GdipIsVisibleRectI(g, 25, 5, -10, 3, &v)); say_dec(v); v = 7; say(" "); say_status(GdipIsVisibleRectI(g, -5, -5, 5, 5, &v)); say_dec(v); }
    end_line(); gp_flush();
}

static void colors(const char *name, DWORD format) {
    static const DWORD IN[] = {0, 0xffffffff, 0xff123456, 0x80aabbcc, 0x00ff0000, 0xff7f7f7f, 0xff808080, 0xff040404, 0x7f0102ff};
    GPOBJ image = 0, g = 0; int i;
    say(name); say(" ");
    say_dec(GdipCreateBitmapFromScan0(8, 8, 0, format, 0, &image)); say_dec(GdipGetImageGraphicsContext(image, &g)); say(" ");
    for (i = 0; i < 9; i++) { DWORD c = IN[i]; say_status(GdipGetNearestColor(g, &c)); say_hex(c); say(" "); }
    end_line(); gp_flush();
    GdipDeleteGraphics(g); GdipDisposeImage(image);
}

void entry(void) {
    DWORD token = gp_start();
    GPOBJ image = 0, g = 0;
    int v = 7, unit = 9; float scale = 9; DWORD c = 5;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(20, 15, 0, 0x26200a, 0, &image);
    GdipGetImageGraphicsContext(image, &g);
    points("plain", g);
    GdipSetPixelOffsetMode(g, 4); points("half", g); GdipSetPixelOffsetMode(g, 0);
    GdipSetClipRect(g, 2, 3, 10, 9, 0); points("clip", g);
    GdipTranslateWorldTransform(g, 5, 1, 0); points("moved", g);
    GdipRotateWorldTransform(g, 45, 0); points("turned", g);
    GdipResetWorldTransform(g); GdipSetClipRect(g, 0, 0, 0, 0, 0); points("empty", g);
    SetLastError(MARK);
    say_status(GdipIsVisiblePoint(0, 1, 1, &v)); say_status(GdipIsVisiblePoint(g, 1, 1, 0)); say_status(GdipIsVisibleRect(0, 1, 1, 1, 1, &v)); say_status(GdipIsVisibleRect(g, 1, 1, 1, 1, 0));
    say_status(GdipGetNearestColor(0, &c)); say_status(GdipGetNearestColor(g, 0)); say_status(GdipResetPageTransform(0)); say_dec(v); end_line();
    GdipSetPageUnit(g, 4); GdipSetPageScale(g, 3);
    say_status(GdipResetPageTransform(g)); GdipGetPageUnit(g, &unit); GdipGetPageScale(g, &scale); say_dec(unit); say(" "); say_hex(*(DWORD *)&scale); end_line(); gp_flush();
    colors("argb", 0x26200a); colors("pargb", 0x000e200b); colors("rgb24", 0x00021808); colors("rgb32", 0x00022009); colors("565", 0x00021006); colors("555", 0x00021005); colors("1555", 0x00061007); colors("48", 0x0010300c); colors("64", 0x0034400d);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
