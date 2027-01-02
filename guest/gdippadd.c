/*
 * GDI+ の道へ線・ベジエ・多角形・長方形を足す関数。値は REAL のビット列か整数。
 * 丸めの向きが出るように、単精度で正確に表せない整数と和を混ぜる。
 */
#include "gdiplus.h"
#include "gdippadd-imports.h"

IMPORT DWORD WINAPI GdipCreatePath(int fill, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePath(GPOBJ path);
IMPORT DWORD WINAPI GdipResetPath(GPOBJ path);
IMPORT DWORD WINAPI GdipGetPointCount(GPOBJ path, DWORD *count);
IMPORT DWORD WINAPI GdipGetPathPoints(GPOBJ path, DWORD *points, int count);
IMPORT DWORD WINAPI GdipGetPathTypes(GPOBJ path, unsigned char *types, int count);
IMPORT DWORD WINAPI GdipStartPathFigure(GPOBJ path);
IMPORT DWORD WINAPI GdipClosePathFigure(GPOBJ path);
IMPORT DWORD WINAPI GdipClosePathFigures(GPOBJ path);

#define ROOM 32

static void look(const char *name, DWORD status, GPOBJ path) {
    DWORD count = UNSET, points[ROOM * 2];
    unsigned char types[ROOM];
    DWORD i;
    say(name);
    say("=");
    say_status(status);
    GdipGetPointCount(path, &count);
    say(" ");
    say_hex(count);
    if (count != 0 && count <= ROOM) {
        GdipGetPathPoints(path, points, (int)count);
        GdipGetPathTypes(path, types, (int)count);
        say_words(points, count * 2);
        for (i = 0; i < count; i++) {
            say(" ");
            say_hex(types[i]);
        }
    }
    end_line();
    gp_flush();
}

/* 一つの呼び出しごとに、道を空にしてから足して書く。 */
#define ADDED(name, call)                   \
    do {                                    \
        DWORD status;                       \
        GdipResetPath(path);                \
        status = (call);                    \
        look((name), status, path);         \
    } while (0)

static void singles(GPOBJ path) {
    static const REAL V[8] = {0x3f800000, 0x40000001, 0x4b7fffff, 0x3f7fffff, 0xbf800000, 0x33800000, 0x7fc00000, 0x7f7fffff};
    int i;
    for (i = 0; i < 8; i++) {
        REAL a = V[i], b = V[(i + 1) % 8], c = V[(i + 2) % 8], d = V[(i + 3) % 8];
        ADDED("line", GdipAddPathLine(path, a, b, c, d));
        ADDED("rectangle", GdipAddPathRectangle(path, a, b, c, d));
        ADDED("bezier", GdipAddPathBezier(path, a, b, c, d, d, c, b, a));
    }
}

static void wholes(GPOBJ path) {
    static const int V[8] = {1, 16777217, -16777219, 2147483647, -2147483647 - 1, 33554435, 0, 7};
    int i;
    for (i = 0; i < 8; i++) {
        int a = V[i], b = V[(i + 1) % 8], c = V[(i + 2) % 8], d = V[(i + 3) % 8];
        ADDED("line.i", GdipAddPathLineI(path, a, b, c, d));
        ADDED("rectangle.i", GdipAddPathRectangleI(path, a, b, c, d));
        ADDED("bezier.i", GdipAddPathBezierI(path, a, b, c, d, d, c, b, a));
    }
}

static void lists(GPOBJ path) {
    static const REAL reals[16] = {0x3f800000, 0x40000000, 0x4b7fffff, 0x3f800001, 0x40400000, 0x40800000, 0xbf800000, 0x33800000,
                                   0x41200000, 0x41300000, 0x3f800000, 0x40000000, 0x3f800000, 0x40000000, 0x41400000, 0x41500000};
    static const int whole[16] = {1, 16777217, -16777219, 2147483647, -2147483647 - 1, 33554435, 7, 9, 11, 13, 1, 16777217, 5, 6, 8, 10};
    static const int counts[6] = {-1, 0, 2, 3, 4, 7};
    int i;
    for (i = 0; i < 6; i++) {
        ADDED("lines", GdipAddPathLine2(path, reals, counts[i]));
        ADDED("lines.i", GdipAddPathLine2I(path, whole, counts[i]));
        ADDED("beziers", GdipAddPathBeziers(path, reals, counts[i]));
        ADDED("beziers.i", GdipAddPathBeziersI(path, whole, counts[i]));
        ADDED("polygon", GdipAddPathPolygon(path, reals, counts[i]));
        ADDED("polygon.i", GdipAddPathPolygonI(path, whole, counts[i]));
        ADDED("rectangles", GdipAddPathRectangles(path, reals, counts[i] < 5 ? counts[i] : 4));
        ADDED("rectangles.i", GdipAddPathRectanglesI(path, whole, counts[i] < 5 ? counts[i] : 4));
    }
}

static void figures(GPOBJ path) {
    GdipResetPath(path);
    look("start", GdipStartPathFigure(path), path);
    GdipAddPathLineI(path, 1, 2, 3, 4);
    look("start.after", GdipStartPathFigure(path), path);
    look("next", GdipAddPathLineI(path, 5, 6, 7, 8), path);
    look("close", GdipClosePathFigure(path), path);
    GdipAddPathLineI(path, 9, 10, 11, 12);
    GdipStartPathFigure(path);
    GdipAddPathLineI(path, 13, 14, 15, 16);
    look("close.all", GdipClosePathFigures(path), path);
}

static void refusals(void) {
    static const REAL reals[8] = {0, 0, 0, 0, 0, 0, 0, 0};
    static const int whole[8] = {0, 0, 0, 0, 0, 0, 0, 0};
    refused("start", GdipStartPathFigure(NULL));
    refused("close", GdipClosePathFigure(NULL));
    refused("close.all", GdipClosePathFigures(NULL));
    refused("line", GdipAddPathLine(NULL, 0, 0, 0, 0));
    refused("line.i", GdipAddPathLineI(NULL, 0, 0, 0, 0));
    refused("rectangle", GdipAddPathRectangle(NULL, 0, 0, 0, 0));
    refused("rectangle.i", GdipAddPathRectangleI(NULL, 0, 0, 0, 0));
    refused("bezier", GdipAddPathBezier(NULL, 0, 0, 0, 0, 0, 0, 0, 0));
    refused("bezier.i", GdipAddPathBezierI(NULL, 0, 0, 0, 0, 0, 0, 0, 0));
    refused("lines", GdipAddPathLine2(NULL, reals, 2));
    refused("lines.i", GdipAddPathLine2I(NULL, whole, 2));
    refused("beziers", GdipAddPathBeziers(NULL, reals, 4));
    refused("beziers.i", GdipAddPathBeziersI(NULL, whole, 4));
    refused("polygon", GdipAddPathPolygon(NULL, reals, 3));
    refused("polygon.i", GdipAddPathPolygonI(NULL, whole, 3));
    refused("rectangles", GdipAddPathRectangles(NULL, reals, 1));
    refused("rectangles.i", GdipAddPathRectanglesI(NULL, whole, 1));
    refused("lines.negative", GdipAddPathLine2(NULL, reals, -1));
    refused("lines.i.negative", GdipAddPathLine2I(NULL, whole, -1));
    refused("beziers.negative", GdipAddPathBeziers(NULL, reals, -1));
    refused("beziers.i.negative", GdipAddPathBeziersI(NULL, whole, -1));
    refused("polygon.negative", GdipAddPathPolygon(NULL, reals, -1));
    refused("polygon.i.negative", GdipAddPathPolygonI(NULL, whole, -1));
    refused("rectangles.negative", GdipAddPathRectangles(NULL, reals, -1));
    refused("rectangles.i.negative", GdipAddPathRectanglesI(NULL, whole, -1));
}

void entry(void) {
    DWORD token;
    GPOBJ path = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdippadd: start\r\n");
    token = gp_start();
    GdipCreatePath(0, &path);
    singles(path);
    wholes(path);
    lists(path);
    figures(path);
    refusals();
    GdipDeletePath(path);
    GdiplusShutdown(token);
    say("gdippadd: end\r\n");
    gp_flush();
    ExitProcess(42);
}
