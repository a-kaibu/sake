/* 道へ足す関数の入口。REAL を値で受けるものは、x64 では XMM レジスタとスタックで float として渡すので、ビット列を float にする関数を挟む。 */
IMPORT DWORD WINAPI GdipAddPathLineI(GPOBJ path, int x1, int y1, int x2, int y2);
IMPORT DWORD WINAPI GdipAddPathRectangleI(GPOBJ path, int x, int y, int width, int height);
IMPORT DWORD WINAPI GdipAddPathBezierI(GPOBJ path, int x1, int y1, int x2, int y2, int x3, int y3, int x4, int y4);
IMPORT DWORD WINAPI GdipAddPathLine2(GPOBJ path, const REAL *points, int count);
IMPORT DWORD WINAPI GdipAddPathLine2I(GPOBJ path, const int *points, int count);
IMPORT DWORD WINAPI GdipAddPathBeziers(GPOBJ path, const REAL *points, int count);
IMPORT DWORD WINAPI GdipAddPathBeziersI(GPOBJ path, const int *points, int count);
IMPORT DWORD WINAPI GdipAddPathPolygon(GPOBJ path, const REAL *points, int count);
IMPORT DWORD WINAPI GdipAddPathPolygonI(GPOBJ path, const int *points, int count);
IMPORT DWORD WINAPI GdipAddPathRectangles(GPOBJ path, const REAL *points, int count);
IMPORT DWORD WINAPI GdipAddPathRectanglesI(GPOBJ path, const int *points, int count);
#ifndef _WIN64
IMPORT DWORD WINAPI GdipAddPathLine(GPOBJ path, REAL x1, REAL y1, REAL x2, REAL y2);
IMPORT DWORD WINAPI GdipAddPathRectangle(GPOBJ path, REAL x, REAL y, REAL width, REAL height);
IMPORT DWORD WINAPI GdipAddPathBezier(GPOBJ path, REAL x1, REAL y1, REAL x2, REAL y2, REAL x3, REAL y3, REAL x4, REAL y4);
#else
int _fltused = 1;

static inline float as_float(REAL bits) {
    union {
        REAL bits;
        float value;
    } both;
    both.bits = bits;
    return both.value;
}

IMPORT DWORD WINAPI GdipAddPathLine(GPOBJ path, float x1, float y1, float x2, float y2);
static DWORD WINAPI bits_GdipAddPathLine(GPOBJ path, REAL x1, REAL y1, REAL x2, REAL y2) {
    return GdipAddPathLine(path, as_float(x1), as_float(y1), as_float(x2), as_float(y2));
}
#define GdipAddPathLine bits_GdipAddPathLine

IMPORT DWORD WINAPI GdipAddPathRectangle(GPOBJ path, float x, float y, float width, float height);
static DWORD WINAPI bits_GdipAddPathRectangle(GPOBJ path, REAL x, REAL y, REAL width, REAL height) {
    return GdipAddPathRectangle(path, as_float(x), as_float(y), as_float(width), as_float(height));
}
#define GdipAddPathRectangle bits_GdipAddPathRectangle

IMPORT DWORD WINAPI GdipAddPathBezier(GPOBJ path, float x1, float y1, float x2, float y2, float x3, float y3, float x4, float y4);
static DWORD WINAPI bits_GdipAddPathBezier(GPOBJ path, REAL x1, REAL y1, REAL x2, REAL y2, REAL x3, REAL y3, REAL x4, REAL y4) {
    return GdipAddPathBezier(path, as_float(x1), as_float(y1), as_float(x2), as_float(y2), as_float(x3), as_float(y3), as_float(x4), as_float(y4));
}
#define GdipAddPathBezier bits_GdipAddPathBezier
#endif
