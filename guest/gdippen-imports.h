/* ペンの関数のうち REAL を値で受けるものの入口。x64 では REAL が XMM レジスタで渡るので、ビット列を float として渡す関数を挟む。 */
#ifndef _WIN64
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePen2(GPOBJ brush, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetPenWidth(GPOBJ pen, REAL width);
IMPORT DWORD WINAPI GdipSetPenMiterLimit(GPOBJ pen, REAL limit);
IMPORT DWORD WINAPI GdipSetPenDashOffset(GPOBJ pen, REAL offset);
#else
int _fltused = 1;

IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, float width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePen2(GPOBJ brush, float width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetPenWidth(GPOBJ pen, float width);
IMPORT DWORD WINAPI GdipSetPenMiterLimit(GPOBJ pen, float limit);
IMPORT DWORD WINAPI GdipSetPenDashOffset(GPOBJ pen, float offset);

static inline float as_float(REAL bits) {
    union {
        REAL bits;
        float value;
    } both;
    both.bits = bits;
    return both.value;
}
#define GdipCreatePen1(color, width, unit, made) GdipCreatePen1((color), as_float(width), (unit), (made))
#define GdipCreatePen2(brush, width, unit, made) GdipCreatePen2((brush), as_float(width), (unit), (made))
#define GdipSetPenWidth(pen, width) GdipSetPenWidth((pen), as_float(width))
#define GdipSetPenMiterLimit(pen, limit) GdipSetPenMiterLimit((pen), as_float(limit))
#define GdipSetPenDashOffset(pen, offset) GdipSetPenDashOffset((pen), as_float(offset))
#endif
