#include "gdiplus.h"
IMPORT DWORD WINAPI GdipCreatePath(int fill, GPOBJ *path);
IMPORT DWORD WINAPI GdipDeletePath(GPOBJ path);
IMPORT DWORD WINAPI GdipGetPointCount(GPOBJ path, int *n);
IMPORT DWORD WINAPI GdipGetPathPoints(GPOBJ path, DWORD *pts, int n);
IMPORT DWORD WINAPI GdipGetPathTypes(GPOBJ path, unsigned char *types, int n);
IMPORT DWORD WINAPI GdipStartPathFigure(GPOBJ path);
IMPORT DWORD WINAPI GdipClosePathFigure(GPOBJ path);
IMPORT DWORD WINAPI GdipClosePathFigures(GPOBJ path);
IMPORT DWORD WINAPI GdipAddPathLine(GPOBJ path, DWORD a, DWORD b, DWORD c, DWORD d);
IMPORT DWORD WINAPI GdipAddPathLineI(GPOBJ path, int a, int b, int c, int d);
IMPORT DWORD WINAPI GdipAddPathLine2(GPOBJ path, const DWORD *p, int n);
IMPORT DWORD WINAPI GdipAddPathLine2I(GPOBJ path, const int *p, int n);
IMPORT DWORD WINAPI GdipAddPathBezier(GPOBJ path, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f, DWORD g, DWORD h);
IMPORT DWORD WINAPI GdipAddPathBezierI(GPOBJ path, int a, int b, int c, int d, int e, int f, int g, int h);
IMPORT DWORD WINAPI GdipAddPathBeziers(GPOBJ path, const DWORD *p, int n);
IMPORT DWORD WINAPI GdipAddPathBeziersI(GPOBJ path, const int *p, int n);
IMPORT DWORD WINAPI GdipAddPathRectangleI(GPOBJ path, int x, int y, int w, int h);
static GPOBJ path;
static void dump(DWORD id, DWORD st) {
    int n = -1, i;
    static DWORD pts[128];
    static unsigned char types[64];
    say("p "); say_hex(id); say(" "); say_hex(st);
    GdipGetPointCount(path, &n);
    say(" "); say_hex((DWORD)n);
    if (n > 0 && n <= 64) {
        GdipGetPathPoints(path, pts, n);
        GdipGetPathTypes(path, types, n);
        for (i = 0; i < n; i++) { say(" "); say_hex(types[i]); say(":"); say_hex(pts[2 * i]); say(","); say_hex(pts[2 * i + 1]); }
    }
    end_line();
    gp_flush();
}
#define FRESH() do { if (path) GdipDeletePath(path); path = 0; GdipCreatePath(0, &path); } while (0)
void entry(void) {
    DWORD token = gp_start();
    static const int LI[10] = {1, 1, 5, 5, 9, 1, 9, 1, 2, 7};
    static const int SOLO[2] = {3, 4};
    static const int BZ[16] = {1, 1, 2, 8, 6, 8, 9, 1, 10, 2, 12, 9, 3, 3, 1, 1};
    static const DWORD LF[10] = {0x3f800000, 0x3f800000, 0x40a00000, 0x40a00000, 0x41100000, 0x3f800000, 0x41100000, 0x3f800000, 0x40000000, 0x40e00000};
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    FRESH(); dump(1, GdipClosePathFigure(path));
    dump(2, GdipStartPathFigure(path));
    dump(3, GdipClosePathFigures(path));
    dump(4, GdipAddPathLineI(path, 1, 1, 5, 5));
    dump(5, GdipAddPathLineI(path, 5, 5, 9, 1));
    dump(6, GdipAddPathLineI(path, 10, 10, 12, 12));
    dump(7, GdipStartPathFigure(path));
    dump(8, GdipAddPathLineI(path, 12, 12, 14, 14));
    dump(9, GdipClosePathFigure(path));
    dump(10, GdipAddPathLineI(path, 14, 14, 16, 12));
    dump(11, GdipClosePathFigure(path));
    dump(12, GdipClosePathFigure(path));
    FRESH(); dump(13, GdipAddPathLineI(path, 1, 1, 1, 1));
    dump(14, GdipAddPathLineI(path, 1, 1, 1, 1));
    dump(15, GdipAddPathLine(path, 0x3f800000, 0x3f800000, 0x3f800000, 0x3f800000));
    FRESH(); dump(16, GdipAddPathRectangleI(path, 2, 2, 4, 4));
    dump(17, GdipAddPathLineI(path, 2, 2, 8, 8));
    FRESH(); for (i = 0; i < 5; i++) dump(20 + i, GdipAddPathLine2I(path, LI, i));
    FRESH(); dump(26, GdipAddPathLine2I(path, SOLO, 1));
    dump(27, GdipAddPathLine2I(path, SOLO, 1));
    dump(28, GdipAddPathLine2I(path, LI, -1));
    dump(30, GdipAddPathLine2(path, LF, 5));
    FRESH(); dump(31, GdipAddPathBezierI(path, 1, 1, 2, 8, 6, 8, 9, 1));
    dump(32, GdipAddPathBezierI(path, 9, 1, 10, 2, 12, 9, 3, 3));
    dump(33, GdipAddPathBezierI(path, 7, 7, 10, 2, 12, 9, 3, 3));
    FRESH(); dump(34, GdipAddPathLineI(path, 0, 0, 1, 1));
    dump(35, GdipAddPathBezierI(path, 1, 1, 2, 8, 6, 8, 9, 1));
    FRESH(); for (i = 0; i < 9; i++) { FRESH(); dump(40 + i, GdipAddPathBeziersI(path, BZ, i)); }
    FRESH(); dump(51, GdipAddPathLineI(path, 0, 0, 1, 1));
    dump(52, GdipAddPathBeziersI(path, BZ, 4));
    dump(53, GdipAddPathBeziers(path, (const DWORD *)LF, 4));
    FRESH(); dump(54, GdipAddPathLineI(path, 1, 1, 5, 5));
    dump(55, GdipStartPathFigure(path));
    dump(56, GdipAddPathLineI(path, 5, 5, 6, 6));
    dump(57, GdipClosePathFigures(path));
    dump(58, GdipStartPathFigure(path));
    dump(59, GdipAddPathLine2I(path, LI, 3));
    dump(60, GdipAddPathBeziersI(path, BZ, -1)); dump(61, GdipAddPathLine2I(path, LI, 0)); FRESH(); dump(62, GdipAddPathLine2I(path, LI, -5));
    say("n "); say_hex(GdipStartPathFigure(0)); say(" "); say_hex(GdipClosePathFigure(0)); say(" "); say_hex(GdipAddPathLineI(0, 1, 1, 2, 2)); say(" "); say_hex(GdipAddPathLine2I(0, LI, 3)); say(" "); say_hex(GdipAddPathBeziersI(0, BZ, 4)); end_line();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
