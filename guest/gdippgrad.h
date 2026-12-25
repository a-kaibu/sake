/* 道のグラデーションの筆のゲスト (gdippgrad・gdippgblend) の共通の部品。 */
#ifndef GDIPPGRAD_H
#define GDIPPGRAD_H

#include "gdiplus.h"

IMPORT DWORD WINAPI GdipCreateMatrix2(REAL m11, REAL m12, REAL m21, REAL m22, REAL dx, REAL dy, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteMatrix(GPOBJ matrix);
IMPORT DWORD WINAPI GdipGetMatrixElements(GPOBJ matrix, REAL *elements);
IMPORT DWORD WINAPI GdipCreatePath(int fill, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePath2(const REAL *points, const unsigned char *types, int count, int fill, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePath(GPOBJ path);
IMPORT DWORD WINAPI GdipAddPathEllipse(GPOBJ path, REAL x, REAL y, REAL width, REAL height);
IMPORT DWORD WINAPI GdipAddPathRectangle(GPOBJ path, REAL x, REAL y, REAL width, REAL height);
IMPORT DWORD WINAPI GdipGetPointCount(GPOBJ path, int *count);
IMPORT DWORD WINAPI GdipCloneBrush(GPOBJ brush, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteBrush(GPOBJ brush);
IMPORT DWORD WINAPI GdipGetBrushType(GPOBJ brush, int *type);
IMPORT DWORD WINAPI GdipCreatePathGradient(const REAL *points, int count, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePathGradientI(const int *points, int count, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePathGradientFromPath(GPOBJ path, GPOBJ *made);
IMPORT DWORD WINAPI GdipGetPathGradientCenterColor(GPOBJ brush, DWORD *color);
IMPORT DWORD WINAPI GdipSetPathGradientCenterColor(GPOBJ brush, DWORD color);
IMPORT DWORD WINAPI GdipGetPathGradientSurroundColorsWithCount(GPOBJ brush, DWORD *colors, int *count);
IMPORT DWORD WINAPI GdipSetPathGradientSurroundColorsWithCount(GPOBJ brush, const DWORD *colors, int *count);
IMPORT DWORD WINAPI GdipGetPathGradientPath(GPOBJ brush, GPOBJ path);
IMPORT DWORD WINAPI GdipGetPathGradientCenterPoint(GPOBJ brush, REAL *point);
IMPORT DWORD WINAPI GdipGetPathGradientCenterPointI(GPOBJ brush, int *point);
IMPORT DWORD WINAPI GdipSetPathGradientCenterPoint(GPOBJ brush, const REAL *point);
IMPORT DWORD WINAPI GdipSetPathGradientCenterPointI(GPOBJ brush, const int *point);
IMPORT DWORD WINAPI GdipGetPathGradientRect(GPOBJ brush, REAL *rect);
IMPORT DWORD WINAPI GdipGetPathGradientRectI(GPOBJ brush, int *rect);
IMPORT DWORD WINAPI GdipGetPathGradientPointCount(GPOBJ brush, int *count);
IMPORT DWORD WINAPI GdipGetPathGradientSurroundColorCount(GPOBJ brush, int *count);
IMPORT DWORD WINAPI GdipSetPathGradientGammaCorrection(GPOBJ brush, BOOL gamma);
IMPORT DWORD WINAPI GdipGetPathGradientGammaCorrection(GPOBJ brush, BOOL *gamma);
IMPORT DWORD WINAPI GdipGetPathGradientBlendCount(GPOBJ brush, int *count);
IMPORT DWORD WINAPI GdipGetPathGradientBlend(GPOBJ brush, REAL *factors, REAL *places, int count);
IMPORT DWORD WINAPI GdipSetPathGradientBlend(GPOBJ brush, const REAL *factors, const REAL *places, int count);
IMPORT DWORD WINAPI GdipGetPathGradientPresetBlendCount(GPOBJ brush, int *count);
IMPORT DWORD WINAPI GdipGetPathGradientPresetBlend(GPOBJ brush, DWORD *colors, REAL *places, int count);
IMPORT DWORD WINAPI GdipSetPathGradientPresetBlend(GPOBJ brush, const DWORD *colors, const REAL *places, int count);
IMPORT DWORD WINAPI GdipSetPathGradientSigmaBlend(GPOBJ brush, REAL focus, REAL scale);
IMPORT DWORD WINAPI GdipSetPathGradientLinearBlend(GPOBJ brush, REAL focus, REAL scale);
IMPORT DWORD WINAPI GdipGetPathGradientWrapMode(GPOBJ brush, int *wrap);
IMPORT DWORD WINAPI GdipSetPathGradientWrapMode(GPOBJ brush, int wrap);
IMPORT DWORD WINAPI GdipGetPathGradientTransform(GPOBJ brush, GPOBJ matrix);
IMPORT DWORD WINAPI GdipSetPathGradientTransform(GPOBJ brush, GPOBJ matrix);
IMPORT DWORD WINAPI GdipResetPathGradientTransform(GPOBJ brush);
IMPORT DWORD WINAPI GdipMultiplyPathGradientTransform(GPOBJ brush, GPOBJ matrix, int order);
IMPORT DWORD WINAPI GdipTranslatePathGradientTransform(GPOBJ brush, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipScalePathGradientTransform(GPOBJ brush, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipRotatePathGradientTransform(GPOBJ brush, REAL degrees, int order);
IMPORT DWORD WINAPI GdipGetPathGradientFocusScales(GPOBJ brush, REAL *x, REAL *y);
IMPORT DWORD WINAPI GdipSetPathGradientFocusScales(GPOBJ brush, REAL x, REAL y);

/* gdipblend.h が呼ぶ、混ぜ方の関数。 */
#define GET_COUNT GdipGetPathGradientBlendCount
#define GET_BLEND GdipGetPathGradientBlend
#define SET_BLEND GdipSetPathGradientBlend
#define GET_PRESET_COUNT GdipGetPathGradientPresetBlendCount
#define GET_PRESET GdipGetPathGradientPresetBlend
#define SET_PRESET GdipSetPathGradientPresetBlend
#define SET_LINEAR GdipSetPathGradientLinearBlend
#define SET_SIGMA GdipSetPathGradientSigmaBlend
#define PRESET_AT_END 1
#include "gdipblend.h"

static GPOBJ plain(void) {
    static const REAL POINTS[8] = {0, 0, 0x42c80000, 0, 0x42c80000, 0x42480000, 0, 0x42480000};
    GPOBJ brush = NULL;
    GdipCreatePathGradient(POINTS, 4, 0, &brush);
    return brush;
}

#endif
