/*
 * 矩形の番地で渡す楕円の領域 (CreateEllipticRgnIndirect) と、多角形の集まりの領域 (CreatePolyPolygonRgn) を、二つの塗り方で測るゲスト。
 */
#include "answer.h"
#include "gdi.h"

IMPORT HRGN WINAPI CreateEllipticRgnIndirect(const RECT *rect);
IMPORT HRGN WINAPI CreatePolyPolygonRgn(const POINT *points, const int *counts, int count, int mode);
IMPORT DWORD WINAPI GetRegionData(HRGN region, DWORD size, void *data);

static void data(const char *name, HRGN region) {
    static DWORD room[2048];
    DWORD error = GetLastError(), i;
    put(name);
    put(region != NULL ? "=made error=" : "=none error=");
    put_hex(error);
    put("\r\n");
    if (region == NULL) return;
    room[2] = 0;
    GetRegionData(region, sizeof room, room);
    words(" box", room + 2, 6);
    for (i = 0; i < room[2]; i++) words(" row", room + 8 + 4 * i, 4);
    DeleteObject(region);
}

#define REGION(name, call) (SetLastError(MARK), data((name), (call)))

void entry(void) {
    static const RECT ellipses[] = {{0, 0, 8, 6}, {3, 5, 20, 22}, {8, 6, 0, 0}, {0, 6, 8, 0}, {0, 0, 0, 6}, {-9, -7, 3, 4}};
    /* 四角の中の四角 (同じ向きと逆向き)、重なる三角、点と線に縮んだ多角形。 */
    static const POINT nested[] = {{0, 0}, {20, 0}, {20, 16}, {0, 16}, {5, 4}, {15, 4}, {15, 12}, {5, 12}};
    static const POINT turned[] = {{0, 0}, {20, 0}, {20, 16}, {0, 16}, {5, 4}, {5, 12}, {15, 12}, {15, 4}};
    static const POINT triangles[] = {{0, 0}, {20, 3}, {6, 18}, {10, -4}, {24, 14}, {-3, 11}, {30, 30}, {40, 30}, {35, 38}};
    static const POINT flat[] = {{1, 1}, {1, 1}, {4, 4}, {9, 4}, {4, 4}, {0, 0}, {6, 0}, {6, 6}};
    static const int fours[] = {4, 4}, threes[] = {3, 3, 3}, mixed[] = {2, 3, 3}, ones[] = {1, 3}, zeros[] = {0, 4}, last[] = {3, 1}, below[] = {3, -3};
    int i, mode;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 6; i++) REGION("ellipse", CreateEllipticRgnIndirect(&ellipses[i]));
    for (mode = 1; mode < 3; mode++) {
        words("mode", &mode, 1);
        REGION("nested", CreatePolyPolygonRgn(nested, fours, 2, mode));
        REGION("turned", CreatePolyPolygonRgn(turned, fours, 2, mode));
        REGION("triangles", CreatePolyPolygonRgn(triangles, threes, 3, mode));
        REGION("triangles.two", CreatePolyPolygonRgn(triangles, threes, 2, mode));
        REGION("single", CreatePolyPolygonRgn(triangles, threes, 1, mode));
        REGION("flat", CreatePolyPolygonRgn(flat, mixed, 3, mode));
    }
    REGION("count.one", CreatePolyPolygonRgn(triangles, ones, 2, 1));
    REGION("count.zero", CreatePolyPolygonRgn(nested, zeros, 2, 1));
    REGION("none", CreatePolyPolygonRgn(nested, fours, 0, 1));
    REGION("negative", CreatePolyPolygonRgn(nested, fours, -1, 1));
    REGION("mode.zero", CreatePolyPolygonRgn(nested, fours, 2, 0));
    REGION("mode.three", CreatePolyPolygonRgn(nested, fours, 2, 3));
    REGION("points.null", CreatePolyPolygonRgn(NULL, fours, 2, 1));
    /* 断る訳が二つある呼び出し。 */
    REGION("none+mode", CreatePolyPolygonRgn(nested, fours, 0, 0));
    REGION("negative+mode", CreatePolyPolygonRgn(nested, fours, -1, 0));
    REGION("count+mode", CreatePolyPolygonRgn(triangles, ones, 2, 0));
    REGION("count+points", CreatePolyPolygonRgn(NULL, ones, 2, 1));
    REGION("negative+points", CreatePolyPolygonRgn(NULL, fours, -1, 1));
    REGION("count.last", CreatePolyPolygonRgn(triangles, last, 2, 1));
    REGION("count.negative", CreatePolyPolygonRgn(triangles, below, 2, 1));
    ExitProcess(42);
}
