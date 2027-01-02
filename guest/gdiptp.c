/* GdipTransformPoints(I) の空間の組、変換、単位と倍率。 */
#include "gdiplus.h"
#include "gdipbmp.h"
int _fltused;
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *g);
IMPORT DWORD WINAPI GdipTransformPoints(GPOBJ g, int to, int from, float *points, int count);
IMPORT DWORD WINAPI GdipTransformPointsI(GPOBJ g, int to, int from, int *points, int count);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, float x, float y, int order);
IMPORT DWORD WINAPI GdipRotateWorldTransform(GPOBJ g, float a, int order);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, float x, float y, int order);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int unit);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, float scale);
IMPORT DWORD WINAPI GdipSetPixelOffsetMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetRenderingOrigin(GPOBJ g, int x, int y);

static void all(const char *name, GPOBJ g) {
    int to, from, i;
    for (to = 0; to < 3; to++) for (from = 0; from < 3; from++) {
        float p[6] = {0, 0, 10.5f, -3.25f, 100, 7};
        int q[6] = {0, 0, 11, -3, 100, 7};
        say(name); say(" "); say_dec(to); say_dec(from); say(" "); say_status(GdipTransformPoints(g, to, from, p, 3)); say_words((const DWORD *)p, 6);
        say(" "); say_status(GdipTransformPointsI(g, to, from, q, 3)); say_words((const DWORD *)q, 6); end_line(); gp_flush();
        (void)i;
    }
}

void entry(void) {
    DWORD token = gp_start();
    GPOBJ image = 0, g = 0;
    float p[2] = {1, 2};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(20, 20, 0, 0x26200a, 0, &image);
    GdipGetImageGraphicsContext(image, &g);
    all("plain", g);
    GdipTranslateWorldTransform(g, 3.5f, -2, 0); GdipRotateWorldTransform(g, 30, 0); GdipScaleWorldTransform(g, 2, 3, 0);
    all("world", g);
    GdipSetPageUnit(g, 2); GdipSetPageScale(g, 2.5f); all("pixel25", g);
    GdipSetPageUnit(g, 4); GdipSetPageScale(g, 1); all("inch", g);
    GdipSetPageUnit(g, 3); all("point", g);
    GdipSetPageUnit(g, 6); GdipSetPageScale(g, 0.5f); all("mm", g);
    GdipSetPageUnit(g, 1); all("display", g);
    GdipSetPageUnit(g, 5); all("document", g);
    GdipSetPageUnit(g, 2); GdipSetPageScale(g, 1); GdipSetPixelOffsetMode(g, 4); GdipSetRenderingOrigin(g, 3, 4); all("offset", g);
    SetLastError(MARK);
    say_status(GdipTransformPoints(0, 0, 2, p, 1)); say_status(GdipTransformPoints(g, 0, 2, 0, 1)); say_status(GdipTransformPoints(g, 0, 2, p, 0));
    say_status(GdipTransformPoints(g, 0, 2, p, -1)); say_status(GdipTransformPoints(g, 3, 2, p, 1)); say_status(GdipTransformPoints(g, 0, -1, p, 1));
    say_words((const DWORD *)p, 2); end_line();
    GdipScaleWorldTransform(g, 0, 0, 0);
    SetLastError(MARK); say_status(GdipTransformPoints(g, 0, 2, p, 1)); say_words((const DWORD *)p, 2); say(" "); say_status(GdipTransformPoints(g, 2, 0, p, 1)); say_words((const DWORD *)p, 2); end_line();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
