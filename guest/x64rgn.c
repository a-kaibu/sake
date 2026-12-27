/*
 * x64 のアプリが領域を作って調べるシナリオ。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。領域の形は RGNDATA の矩形で書き、出力には、
 * 実行のたびに変わる値 (ハンドル) を含めない。
 */
#include "out.h"

typedef void *HRGN;
typedef struct {
    LONG x, y;
} POINT;
typedef struct {
    LONG left, top, right, bottom;
} RECT;
typedef struct {
    float m11, m12, m21, m22, dx, dy;
} XFORM;

IMPORT HRGN WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT HRGN WINAPI CreateRectRgnIndirect(const RECT *rect);
IMPORT HRGN WINAPI CreateEllipticRgn(int left, int top, int right, int bottom);
IMPORT HRGN WINAPI CreateEllipticRgnIndirect(const RECT *rect);
IMPORT HRGN WINAPI CreateRoundRectRgn(int left, int top, int right, int bottom, int width, int height);
IMPORT HRGN WINAPI CreatePolygonRgn(const POINT *points, int count, int mode);
IMPORT HRGN WINAPI CreatePolyPolygonRgn(const POINT *points, const int *counts, int polygons, int mode);
IMPORT HRGN WINAPI ExtCreateRegion(const XFORM *xform, DWORD count, const void *data);
IMPORT BOOL WINAPI SetRectRgn(HRGN region, int left, int top, int right, int bottom);
IMPORT int WINAPI CombineRgn(HRGN into, HRGN first, HRGN second, int mode);
IMPORT BOOL WINAPI PtInRegion(HRGN region, int x, int y);
IMPORT BOOL WINAPI RectInRegion(HRGN region, const RECT *rect);
IMPORT int WINAPI OffsetRgn(HRGN region, int dx, int dy);
IMPORT BOOL WINAPI EqualRgn(HRGN first, HRGN second);
IMPORT DWORD WINAPI GetRegionData(HRGN region, DWORD count, void *data);
IMPORT int WINAPI GetRgnBox(HRGN region, RECT *rect);
IMPORT BOOL WINAPI DeleteObject(void *object);

/* 浮動小数点の定数を渡すと、リンクに要る印。 */
int _fltused;

#define ROOM 4096

static DWORD data[ROOM / 4];

/* 領域の複雑さと矩形の並びを書く。 */
static void shape(const char *name, HRGN region) {
    DWORD error = GetLastError();
    RECT box = {-1, -1, -1, -1};
    DWORD size, at;
    line(name, region != 0);
    line("  error", error);
    if (!region) {
        SetLastError(0);
        return;
    }
    line("  box", (DWORD)GetRgnBox(region, &box));
    line("  left", (DWORD)box.left);
    line("  top", (DWORD)box.top);
    line("  right", (DWORD)box.right);
    line("  bottom", (DWORD)box.bottom);
    size = GetRegionData(region, 0, 0);
    line("  size", size);
    line("  written", GetRegionData(region, ROOM, data));
    for (at = 0; at < data[2]; at++) {
        put(" ");
        put_hex(data[8 + at * 4]);
        put(",");
        put_hex(data[9 + at * 4]);
        put(",");
        put_hex(data[10 + at * 4]);
        put(",");
        put_hex(data[11 + at * 4]);
        put("\r\n");
    }
    SetLastError(0);
}

static void made(void) {
    static const RECT rect = {9, 7, 1, 2};
    static const RECT thin = {3, 3, 3, 9};
    static const POINT points[] = {{1, 1}, {12, 3}, {4, 11}, {10, 0}, {10, 12}, {0, 6}};
    static const int counts[] = {3, 3};
    static const int short_counts[] = {3, 1};
    static const int bad_counts[] = {3, -1};
    shape("rect", CreateRectRgn(9, 7, 1, 2));
    shape("rectindirect", CreateRectRgnIndirect(&rect));
    shape("thin", CreateRectRgnIndirect(&thin));
    shape("ellipse", CreateEllipticRgn(1, 1, 12, 9));
    shape("ellipseindirect", CreateEllipticRgnIndirect(&rect));
    shape("round", CreateRoundRectRgn(1, 1, 14, 11, 5, 5));
    shape("winding", CreatePolygonRgn(points, 6, 2));
    shape("alternate", CreatePolygonRgn(points, 6, 1));
    shape("onepoint", CreatePolygonRgn(points, 1, 1));
    shape("nomode", CreatePolygonRgn(points, 6, 3));
    shape("polygons", CreatePolyPolygonRgn(points, counts, 2, 2));
    shape("shortpolygon", CreatePolyPolygonRgn(points, short_counts, 2, 1));
    shape("badpolygon", CreatePolyPolygonRgn(points, bad_counts, 2, 1));
    shape("negative", CreatePolyPolygonRgn(points, counts, -1, 1));
    shape("none", CreatePolyPolygonRgn(points, counts, 0, 1));
}

static void asked(void) {
    static const RECT inside = {2, 3, 4, 5};
    static const RECT away = {20, 20, 30, 30};
    static const XFORM identity = {1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f};
    static DWORD saved[ROOM / 4];
    HRGN a = CreateRectRgn(0, 0, 10, 10);
    HRGN b = CreateRectRgn(5, 5, 15, 15);
    HRGN c = CreateRectRgn(0, 0, 0, 0);
    DWORD size;
    int mode;
    for (mode = 0; mode <= 6; mode++) {
        line("combine", (DWORD)CombineRgn(c, a, b, mode));
        shape("  result", c);
    }
    line("combinenull", (DWORD)CombineRgn(c, a, 0, 2));
    line("copynull", (DWORD)CombineRgn(c, a, 0, 5));
    line("in", (DWORD)PtInRegion(a, 0, 0));
    line("right", (DWORD)PtInRegion(a, 10, 0));
    line("nullin", (DWORD)PtInRegion(0, 0, 0));
    line("overlap", (DWORD)RectInRegion(a, &inside));
    line("away", (DWORD)RectInRegion(a, &away));
    line("offset", (DWORD)OffsetRgn(a, -3, 4));
    shape("  moved", a);
    line("set", (DWORD)SetRectRgn(c, 7, 8, 2, 3));
    shape("  set", c);
    line("same", (DWORD)EqualRgn(c, c));
    line("differ", (DWORD)EqualRgn(a, b));
    line("small", GetRegionData(0, 0, 0));
    CombineRgn(c, a, b, 3);
    size = GetRegionData(c, ROOM, saved);
    shape("again", ExtCreateRegion(0, size, saved));
    shape("identity", ExtCreateRegion(&identity, size, saved));
    shape("nodata", ExtCreateRegion(0, size, 0));
    shape("cut", ExtCreateRegion(0, 31, saved));
    saved[2]++; /* 矩形の数を、渡す大きさに入らない数にする。 */
    shape("short", ExtCreateRegion(0, size, saved));
    DeleteObject(a);
    DeleteObject(b);
    DeleteObject(c);
}

/* 呼び出し一つの答えと、それが残す最後のエラー。 */
#define TOLD(name, call)                                  \
    do {                                                  \
        DWORD answer;                                     \
        SetLastError(0);                                  \
        answer = (DWORD)(call);                           \
        line(name, answer);                               \
        line("  error", GetLastError());                  \
    } while (0)

/* NULL のハンドル、知らないモード、足りない引数が残す最後のエラー。 */
static void errors(void) {
    static const RECT rect = {1, 1, 4, 4};
    static const POINT points[] = {{1, 1}, {12, 3}, {4, 11}};
    static const int counts[] = {3};
    static DWORD saved[ROOM / 4];
    RECT box;
    HRGN a = CreateRectRgn(0, 0, 10, 10);
    HRGN c = CreateRectRgn(0, 0, 0, 0);
    DWORD size = GetRegionData(a, ROOM, saved);
    TOLD("nullfirst", CombineRgn(c, 0, a, 2));
    TOLD("nullsecond", CombineRgn(c, a, 0, 2));
    TOLD("nullinto", CombineRgn(0, a, a, 2));
    TOLD("nullcopy", CombineRgn(c, 0, 0, 5));
    TOLD("modezero", CombineRgn(c, a, a, 0));
    TOLD("modesix", CombineRgn(c, a, a, 6));
    TOLD("modenull", CombineRgn(0, 0, 0, 0));
    TOLD("ptnull", PtInRegion(0, 1, 1));
    TOLD("rectnull", RectInRegion(0, &rect));
    TOLD("offsetnull", OffsetRgn(0, 1, 1));
    TOLD("equalfirst", EqualRgn(0, a));
    TOLD("equalsecond", EqualRgn(a, 0));
    TOLD("datanull", GetRegionData(0, 0, 0));
    TOLD("boxnull", GetRgnBox(0, &box));
    TOLD("setnull", SetRectRgn(0, 1, 1, 2, 2));
    TOLD("nopoints", CreatePolygonRgn(0, 3, 1) != 0);
    TOLD("zeropoints", CreatePolygonRgn(points, 0, 1) != 0);
    TOLD("onepoint", CreatePolygonRgn(points, 1, 1) != 0);
    TOLD("badfill", CreatePolygonRgn(points, 3, 3) != 0);
    TOLD("nopolygons", CreatePolyPolygonRgn(points, counts, 0, 1) != 0);
    TOLD("polyfill", CreatePolyPolygonRgn(points, counts, 1, 3) != 0);
    TOLD("extnodata", ExtCreateRegion(0, size, 0) != 0);
    TOLD("extsmall", ExtCreateRegion(0, 31, saved) != 0);
    TOLD("extheader", ExtCreateRegion(0, 32, saved) != 0);
    saved[3] = 0;
    TOLD("extnosize", ExtCreateRegion(0, size - 1, saved) != 0);
    saved[2] = 2;
    saved[3] = 32;
    TOLD("extbothlarge", ExtCreateRegion(0, size, saved) != 0);
    saved[2] = 1;
    saved[3] = 4096;
    TOLD("extbigsize", ExtCreateRegion(0, size, saved) != 0);
    TOLD("extbelow", ExtCreateRegion(0, 47, saved) != 0);
    saved[2] = 4;
    TOLD("extthree", ExtCreateRegion(0, 95, saved) != 0);
    TOLD("extone", ExtCreateRegion(0, 48, saved) != 0);
    saved[2] = 0;
    TOLD("extempty", ExtCreateRegion(0, 32, saved) != 0);
    DeleteObject(a);
    DeleteObject(c);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(0);
    made();
    asked();
    errors();
    ExitProcess(42);
}
