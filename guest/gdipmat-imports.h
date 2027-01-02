/* GDI+ の行列の関数の入口。回転は x86 だけにある (`TURNS`)。gdipmat.c が含む。 */
IMPORT DWORD WINAPI GdipCreateMatrix(GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateMatrix3(const REAL *rect, const REAL *points, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateMatrix3I(const int *rect, const int *points, GPOBJ *made);
IMPORT DWORD WINAPI GdipCloneMatrix(GPOBJ matrix, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteMatrix(GPOBJ matrix);
IMPORT DWORD WINAPI GdipMultiplyMatrix(GPOBJ matrix, GPOBJ by, int order);
IMPORT DWORD WINAPI GdipInvertMatrix(GPOBJ matrix);
IMPORT DWORD WINAPI GdipTransformMatrixPoints(GPOBJ matrix, REAL *points, int count);
IMPORT DWORD WINAPI GdipTransformMatrixPointsI(GPOBJ matrix, int *points, int count);
IMPORT DWORD WINAPI GdipVectorTransformMatrixPoints(GPOBJ matrix, REAL *points, int count);
IMPORT DWORD WINAPI GdipVectorTransformMatrixPointsI(GPOBJ matrix, int *points, int count);
#ifndef _WIN64
#define TURNS
IMPORT DWORD WINAPI GdipCreateMatrix2(REAL m11, REAL m12, REAL m21, REAL m22, REAL dx, REAL dy, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetMatrixElements(GPOBJ matrix, REAL m11, REAL m12, REAL m21, REAL m22, REAL dx, REAL dy);
IMPORT DWORD WINAPI GdipTranslateMatrix(GPOBJ matrix, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipScaleMatrix(GPOBJ matrix, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipRotateMatrix(GPOBJ matrix, REAL angle, int order);
IMPORT DWORD WINAPI GdipShearMatrix(GPOBJ matrix, REAL x, REAL y, int order);
#else
/* x64 では REAL が XMM レジスタで渡るので、ビット列を float として渡す入口を挟む。 */
int _fltused = 1;

static inline float as_float(REAL bits) {
    union {
        REAL bits;
        float value;
    } both;
    both.bits = bits;
    return both.value;
}

IMPORT DWORD WINAPI GdipCreateMatrix2(float m11, float m12, float m21, float m22, float dx, float dy, GPOBJ *made);
static DWORD WINAPI bits_GdipCreateMatrix2(REAL m11, REAL m12, REAL m21, REAL m22, REAL dx, REAL dy, GPOBJ *made) {
    return GdipCreateMatrix2(as_float(m11), as_float(m12), as_float(m21), as_float(m22), as_float(dx), as_float(dy), made);
}
#define GdipCreateMatrix2 bits_GdipCreateMatrix2

IMPORT DWORD WINAPI GdipSetMatrixElements(GPOBJ matrix, float m11, float m12, float m21, float m22, float dx, float dy);
static DWORD WINAPI bits_GdipSetMatrixElements(GPOBJ matrix, REAL m11, REAL m12, REAL m21, REAL m22, REAL dx, REAL dy) {
    return GdipSetMatrixElements(matrix, as_float(m11), as_float(m12), as_float(m21), as_float(m22), as_float(dx), as_float(dy));
}
#define GdipSetMatrixElements bits_GdipSetMatrixElements

IMPORT DWORD WINAPI GdipTranslateMatrix(GPOBJ matrix, float x, float y, int order);
static DWORD WINAPI bits_GdipTranslateMatrix(GPOBJ matrix, REAL x, REAL y, int order) {
    return GdipTranslateMatrix(matrix, as_float(x), as_float(y), order);
}
#define GdipTranslateMatrix bits_GdipTranslateMatrix

IMPORT DWORD WINAPI GdipScaleMatrix(GPOBJ matrix, float x, float y, int order);
static DWORD WINAPI bits_GdipScaleMatrix(GPOBJ matrix, REAL x, REAL y, int order) {
    return GdipScaleMatrix(matrix, as_float(x), as_float(y), order);
}
#define GdipScaleMatrix bits_GdipScaleMatrix

IMPORT DWORD WINAPI GdipShearMatrix(GPOBJ matrix, float x, float y, int order);
static DWORD WINAPI bits_GdipShearMatrix(GPOBJ matrix, REAL x, REAL y, int order) {
    return GdipShearMatrix(matrix, as_float(x), as_float(y), order);
}
#define GdipShearMatrix bits_GdipShearMatrix
#endif
IMPORT DWORD WINAPI GdipGetMatrixElements(GPOBJ matrix, REAL *elements);
IMPORT DWORD WINAPI GdipIsMatrixInvertible(GPOBJ matrix, BOOL *answer);
IMPORT DWORD WINAPI GdipIsMatrixIdentity(GPOBJ matrix, BOOL *answer);
IMPORT DWORD WINAPI GdipIsMatrixEqual(GPOBJ matrix, GPOBJ other, BOOL *answer);
