/* GdipGetPathLastPoint、GdipReversePath、GdipAddPathPath、GdipSetEmpty/SetInfinite。 */
#include "gdiplus.h"
#include "gdipbmp.h"
int _fltused;
IMPORT DWORD WINAPI GdipCreatePath(int fill, GPOBJ *path);
IMPORT DWORD WINAPI GdipDeletePath(GPOBJ path);
IMPORT DWORD WINAPI GdipAddPathLine(GPOBJ path, float a, float b, float c, float d);
IMPORT DWORD WINAPI GdipAddPathRectangle(GPOBJ path, float x, float y, float w, float h);
IMPORT DWORD WINAPI GdipAddPathBezier(GPOBJ path, float a, float b, float c, float d, float e, float f, float g, float h);
IMPORT DWORD WINAPI GdipStartPathFigure(GPOBJ path);
IMPORT DWORD WINAPI GdipClosePathFigure(GPOBJ path);
IMPORT DWORD WINAPI GdipGetPointCount(GPOBJ path, int *count);
IMPORT DWORD WINAPI GdipGetPathPoints(GPOBJ path, float *points, int count);
IMPORT DWORD WINAPI GdipGetPathTypes(GPOBJ path, unsigned char *types, int count);
IMPORT DWORD WINAPI GdipGetPathFillMode(GPOBJ path, int *mode);
IMPORT DWORD WINAPI GdipGetPathLastPoint(GPOBJ path, float *point);
IMPORT DWORD WINAPI GdipReversePath(GPOBJ path);
IMPORT DWORD WINAPI GdipAddPathPath(GPOBJ path, GPOBJ added, int connect);
IMPORT DWORD WINAPI GdipCreateRegionRect(const float *rect, GPOBJ *region);
IMPORT DWORD WINAPI GdipSetEmpty(GPOBJ region);
IMPORT DWORD WINAPI GdipSetInfinite(GPOBJ region);
IMPORT DWORD WINAPI GdipIsEmptyRegion(GPOBJ region, GPOBJ g, int *empty);
IMPORT DWORD WINAPI GdipGetRegionBounds(GPOBJ region, GPOBJ g, float *rect);
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *g);

static void dump(const char *name, GPOBJ p) {
    int n = 0, i; float pts[64]; unsigned char types[32]; float last[2] = {-7, -7}; DWORD s;
    GdipGetPointCount(p, &n);
    say(name); say(" n="); say_dec(n);
    if (n > 0 && n <= 32) {
        GdipGetPathPoints(p, pts, n); GdipGetPathTypes(p, types, n);
        for (i = 0; i < n; i++) { say(" "); say_hex(types[i]); say(":"); say_words((const DWORD *)&pts[2 * i], 2); }
    }
    SetLastError(MARK); s = GdipGetPathLastPoint(p, last); say(" L "); say_status(s); say_words((const DWORD *)last, 2);
    { int mode = 9; GdipGetPathFillMode(p, &mode); say(" m"); say_dec(mode); }
    end_line(); gp_flush();
}

static GPOBJ made(int kind) {
    GPOBJ p = 0;
    GdipCreatePath(kind == 5 ? 1 : 0, &p);
    if (kind == 1) { GdipAddPathLine(p, 1, 2, 3, 4); }
    if (kind == 2) { GdipAddPathRectangle(p, 10, 10, 5, 4); GdipAddPathLine(p, 1, 2, 3, 4); }
    if (kind == 3) { GdipAddPathBezier(p, 0, 0, 1, 5, 6, 2, 9, 9); GdipAddPathLine(p, 20, 20, 30, 25); GdipClosePathFigure(p); GdipAddPathLine(p, 5, 6, 7, 8); GdipAddPathBezier(p, 7, 8, 1, 1, 2, 2, 3, 3); }
    if (kind == 4) { GdipAddPathLine(p, 1, 1, 2, 2); GdipStartPathFigure(p); GdipAddPathLine(p, 8, 8, 9, 9); }
    if (kind == 5) { GdipAddPathLine(p, 3, 4, 40, 40); }
    return p;
}

void entry(void) {
    DWORD token = gp_start();
    int a, b, c; GPOBJ image = 0, g = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (a = 0; a < 5; a++) {
        char name[4]; GPOBJ p = made(a);
        name[0] = 'p'; name[1] = '0' + a; name[2] = 0;
        dump(name, p);
        say_status(GdipReversePath(p)); end_line();
        name[0] = 'r'; dump(name, p);
        GdipDeletePath(p);
    }
    for (a = 0; a < 5; a++) for (b = 0; b < 6; b++) for (c = 0; c < 2; c++) {
        char name[6]; GPOBJ p, q;
        if (!(a == 0 || a == 1 || a == 3) || !(b == 0 || b == 3 || b == 4 || b == 5)) continue;
        p = made(a); q = made(b);
        name[0] = 'a'; name[1] = '0' + a; name[2] = '0' + b; name[3] = '0' + c; name[4] = 0;
        say_status(GdipAddPathPath(p, q, c)); dump(name, p);
        GdipDeletePath(p); GdipDeletePath(q);
    }
    { float last[2] = {1, 1}; GPOBJ p = made(1);
      SetLastError(MARK);
      say_status(GdipGetPathLastPoint(0, last)); say_status(GdipGetPathLastPoint(p, 0)); say_status(GdipReversePath(0)); say_status(GdipAddPathPath(0, p, 0)); say_status(GdipAddPathPath(p, 0, 0));
      say_status(GdipAddPathPath(p, p, 0)); end_line(); dump("self", p); }
    GdipCreateBitmapFromScan0(8, 8, 0, 0x26200a, 0, &image); GdipGetImageGraphicsContext(image, &g);
    { static const float R[4] = {1, 2, 3, 4}; GPOBJ r = 0; int empty = 7; float at[4];
      GdipCreateRegionRect(R, &r);
      say_status(GdipSetEmpty(r)); GdipIsEmptyRegion(r, g, &empty); say_dec(empty); GdipGetRegionBounds(r, g, at); say_words((const DWORD *)at, 4); say(" ");
      say_status(GdipSetInfinite(r)); GdipIsEmptyRegion(r, g, &empty); say_dec(empty); GdipGetRegionBounds(r, g, at); say_words((const DWORD *)at, 4); say(" ");
      SetLastError(MARK); say_status(GdipSetEmpty(0)); say_status(GdipSetInfinite(0)); end_line(); }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
