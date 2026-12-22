/* d2d1.dll の行列・三角関数・長さ・色空間の関数の宣言。float の引数は 32 ビットのビットの並び (DWORD) で渡す
 * (stdcall のスタックの上では同じ)。値を浮動小数点のレジスタに載せないので、信号を出す NaN もそのまま渡る。 */
#ifndef SAKE_GUEST_D2DMATH_H
#define SAKE_GUEST_D2DMATH_H

#include "win.h"

/* D2D1_MATRIX_3X2_F・D2D1_COLOR_F の float のビット。 */
typedef struct {
    DWORD m[6];
} Matrix;
typedef struct {
    DWORD c[4];
} Color;

IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);

IMPORT void WINAPI D2D1SinCos(DWORD angle, DWORD *s, DWORD *c);
IMPORT float WINAPI D2D1Tan(DWORD angle);
IMPORT float WINAPI D2D1Vec3Length(DWORD x, DWORD y, DWORD z);
IMPORT void WINAPI D2D1MakeRotateMatrix(DWORD angle, DWORD x, DWORD y, Matrix *matrix);
IMPORT void WINAPI D2D1MakeSkewMatrix(DWORD angle_x, DWORD angle_y, DWORD x, DWORD y, Matrix *matrix);
IMPORT BOOL WINAPI D2D1IsMatrixInvertible(const Matrix *matrix);
IMPORT BOOL WINAPI D2D1InvertMatrix(Matrix *matrix);
/* 構造体を返す関数は、結果の番地を隠れた先頭の引数に取り、EAX で返す。 */
IMPORT Color *WINAPI D2D1ConvertColorSpace(Color *result, DWORD from, DWORD to, const Color *color);

/* 浮動小数点を使う像にリンカが求める印 (C のランタイムを使わないので自分で置く)。 */
int _fltused = 0;

/* float の値のビット。 */
static inline DWORD bits_of(float value) {
    union {
        float value;
        DWORD bits;
    } u;
    u.value = value;
    return u.bits;
}

#endif
