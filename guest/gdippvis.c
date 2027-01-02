/* GdipIsVisiblePathPoint(I) の境目。 */
#include "gdiplus.h"
#include "gdipbmp.h"
int _fltused;
IMPORT DWORD WINAPI GdipCreatePath(int fill, GPOBJ *path);
IMPORT DWORD WINAPI GdipAddPathRectangle(GPOBJ path, float x, float y, float w, float h);
IMPORT DWORD WINAPI GdipAddPathLine(GPOBJ path, float a, float b, float c, float d);
IMPORT DWORD WINAPI GdipAddPathEllipse(GPOBJ path, float x, float y, float w, float h);
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *g);
IMPORT DWORD WINAPI GdipIsVisiblePathPoint(GPOBJ path, float x, float y, GPOBJ g, int *out);
IMPORT DWORD WINAPI GdipIsVisiblePathPointI(GPOBJ path, int x, int y, GPOBJ g, int *out);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, float x, float y, int order);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, float x, float y, int order);
IMPORT DWORD WINAPI GdipRotateWorldTransform(GPOBJ g, float a, int order);
IMPORT DWORD WINAPI GdipResetWorldTransform(GPOBJ g);
IMPORT DWORD WINAPI GdipSetPixelOffsetMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int unit);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, float scale);
IMPORT DWORD WINAPI GdipSetClipRect(GPOBJ g, float x, float y, float w, float h, int mode);

static void grid(const char *name, GPOBJ p, GPOBJ g) {
    int x, y;
    say(name); say(" ");
    for (y = -2; y < 16; y++) {
        for (x = -2; x < 22; x++) { int v = 7; DWORD s = GdipIsVisiblePathPoint(p, x * 1.0f, y * 1.0f, g, &v); say_dec(s ? 9 : v); }
        say("|");
    }
    end_line(); say(name); say(" h ");
    for (x = 0; x < 88; x++) { int v = 7; GdipIsVisiblePathPoint(p, x * 0.25f - 1, 5.0f, g, &v); say_dec(v); }
    say(" ");
    for (x = 0; x < 72; x++) { int v = 7; GdipIsVisiblePathPoint(p, 7.0f, x * 0.25f - 1, g, &v); say_dec(v); }
    end_line(); gp_flush();
}

static GPOBJ shape(int kind) {
    GPOBJ p = 0;
    GdipCreatePath(kind == 4 ? 1 : 0, &p);
    if (kind == 0) GdipAddPathRectangle(p, 2, 3, 10, 7);
    if (kind == 1) GdipAddPathRectangle(p, 2.5f, 3.25f, 10.25f, 7.25f);
    if (kind == 2) GdipAddPathEllipse(p, 1, 1, 16, 11);
    if (kind == 3) { GdipAddPathLine(p, 1, 1, 18, 3); GdipAddPathLine(p, 18, 3, 6, 13); }
    if (kind == 4) { GdipAddPathRectangle(p, 2, 2, 14, 10); GdipAddPathRectangle(p, 5, 4, 5, 4); }
    return p;
}

void entry(void) {
    DWORD token = gp_start();
    GPOBJ image = 0, g = 0, p; int k; char name[4];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(40, 40, 0, 0x26200a, 0, &image);
    GdipGetImageGraphicsContext(image, &g);
    for (k = 0; k < 5; k++) { name[0] = 'n'; name[1] = '0' + k; name[2] = 0; p = shape(k); grid(name, p, 0); name[0] = 'g'; grid(name, p, g); }
    p = shape(1);
    GdipTranslateWorldTransform(g, 3, 1, 0); grid("move", p, g);
    GdipScaleWorldTransform(g, 1.5f, 1.25f, 0); grid("scale", p, g);
    GdipResetWorldTransform(g); GdipRotateWorldTransform(g, 20, 0); grid("turn", p, g); GdipResetWorldTransform(g);
    GdipSetPixelOffsetMode(g, 4); grid("half", p, g); GdipSetPixelOffsetMode(g, 0);
    GdipSetPageUnit(g, 2); GdipSetPageScale(g, 2); grid("page", p, g); GdipSetPageScale(g, 1);
    GdipSetClipRect(g, 0, 0, 5, 5, 0); grid("clip", p, g);
    { int v = 7; SetLastError(MARK);
      say_status(GdipIsVisiblePathPoint(0, 1, 1, 0, &v)); say_status(GdipIsVisiblePathPoint(p, 1, 1, 0, 0)); say_status(GdipIsVisiblePathPointI(p, 5, 6, 0, &v)); say_dec(v); end_line(); }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
