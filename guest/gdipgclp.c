/* GdipGetClip、GdipSetClipGraphics、GdipSetClipHrgn の座標。 */
#include "gdiplus.h"
#include "gdipbmp.h"
int _fltused;
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *g);
IMPORT DWORD WINAPI GdipCreateRegion(GPOBJ *region);
IMPORT DWORD WINAPI GdipCreateRegionRect(const float *rect, GPOBJ *region);
IMPORT DWORD WINAPI GdipGetRegionBounds(GPOBJ region, GPOBJ g, float *rect);
IMPORT DWORD WINAPI GdipIsEmptyRegion(GPOBJ region, GPOBJ g, int *empty);
IMPORT DWORD WINAPI GdipGetClip(GPOBJ g, GPOBJ region);
IMPORT DWORD WINAPI GdipSetClipGraphics(GPOBJ g, GPOBJ from, int mode);
IMPORT DWORD WINAPI GdipSetClipHrgn(GPOBJ g, void *hrgn, int mode);
IMPORT DWORD WINAPI GdipSetClipRect(GPOBJ g, float x, float y, float w, float h, int mode);
IMPORT DWORD WINAPI GdipGetClipBounds(GPOBJ g, float *rect);
IMPORT DWORD WINAPI GdipResetClip(GPOBJ g);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, float x, float y, int order);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, float x, float y, int order);
IMPORT DWORD WINAPI GdipResetWorldTransform(GPOBJ g);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int unit);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, float scale);
IMPORT void *WINAPI CreateRectRgn(int a, int b, int c, int d);
IMPORT int WINAPI DeleteObject(void *object);

static void show(const char *name, GPOBJ g, GPOBJ other) {
    GPOBJ r = 0; float a[4], b[4]; int empty = 7;
    GdipCreateRegion(&r);
    say(name); say(" "); say_status(GdipGetClip(g, r));
    GdipGetRegionBounds(r, other, a); say_words((const DWORD *)a, 4);
    GdipIsEmptyRegion(r, other, &empty); say_dec(empty);
    say(" c "); GdipGetClipBounds(g, b); say_words((const DWORD *)b, 4); end_line(); gp_flush();
}

void entry(void) {
    DWORD token = gp_start();
    GPOBJ image = 0, g = 0, h = 0, image2 = 0, plain = 0, image3 = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(40, 30, 0, 0x26200a, 0, &image); GdipGetImageGraphicsContext(image, &g);
    GdipCreateBitmapFromScan0(40, 30, 0, 0x26200a, 0, &image2); GdipGetImageGraphicsContext(image2, &h);
    GdipCreateBitmapFromScan0(40, 30, 0, 0x26200a, 0, &image3); GdipGetImageGraphicsContext(image3, &plain);
    show("none", g, plain);
    GdipSetClipRect(g, 2, 3, 10, 9, 0); show("rect", g, plain);
    GdipTranslateWorldTransform(g, 5, 1, 0); show("moved", g, plain);
    GdipScaleWorldTransform(g, 2, 2, 0); show("scaled", g, plain);
    GdipResetWorldTransform(g); GdipSetClipRect(g, 20, 5, 5, 5, 2); show("two", g, plain);
    GdipSetClipRect(g, 0, 0, 0, 0, 0); show("empty", g, plain);
    GdipSetPageUnit(g, 2); GdipSetPageScale(g, 2); GdipSetClipRect(g, 2, 3, 4, 5, 0); show("page", g, plain); GdipSetPageScale(g, 1);
    GdipResetClip(g);
    /* from another graphics */
    GdipTranslateWorldTransform(h, 3, 2, 0); GdipSetClipRect(h, 1, 1, 8, 8, 0);
    say_status(GdipSetClipGraphics(g, h, 0)); say(" "); show("copy", g, plain);
    GdipTranslateWorldTransform(g, 10, 10, 0); say_status(GdipSetClipGraphics(g, h, 0)); show("copymoved", g, plain); GdipResetWorldTransform(g);
    say_status(GdipSetClipRect(g, 0, 0, 7, 7, 0)); say_status(GdipSetClipGraphics(g, h, 1)); show("inter", g, plain);
    { void *rgn = CreateRectRgn(4, 5, 14, 12);
      GdipResetClip(g); say_status(GdipSetClipHrgn(g, rgn, 0)); show("hrgn", g, plain);
      GdipTranslateWorldTransform(g, 5, 5, 0); say_status(GdipSetClipHrgn(g, rgn, 0)); GdipResetWorldTransform(g); show("hrgnmoved", g, plain);
      GdipSetPageUnit(g, 2); GdipSetPageScale(g, 2); say_status(GdipSetClipHrgn(g, rgn, 0)); GdipSetPageScale(g, 1); show("hrgnpage", g, plain);
      DeleteObject(rgn); show("hrgnafter", g, plain);
      SetLastError(MARK); say_status(GdipSetClipHrgn(g, 0, 0)); show("hrgnnull", g, plain); }
    SetLastError(MARK);
    say_status(GdipGetClip(0, plain)); say_status(GdipGetClip(g, 0)); say_status(GdipSetClipGraphics(0, h, 0)); say_status(GdipSetClipGraphics(g, 0, 0)); say_status(GdipSetClipGraphics(g, h, 6)); say_status(GdipSetClipHrgn(0, 0, 0)); say_status(GdipSetClipGraphics(g, g, 0)); end_line();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
