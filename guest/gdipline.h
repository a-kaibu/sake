/* 線のグラデーションの筆のゲスト (gdipline・gdipblend) の共通の部品。 */
#ifndef GDIPLINE_H
#define GDIPLINE_H

#include "gdiplus.h"

IMPORT DWORD WINAPI GdipCreateMatrix2(REAL m11, REAL m12, REAL m21, REAL m22, REAL dx, REAL dy, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteMatrix(GPOBJ matrix);
IMPORT DWORD WINAPI GdipGetMatrixElements(GPOBJ matrix, REAL *elements);
IMPORT DWORD WINAPI GdipCloneBrush(GPOBJ brush, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteBrush(GPOBJ brush);
IMPORT DWORD WINAPI GdipGetBrushType(GPOBJ brush, int *type);
IMPORT DWORD WINAPI GdipCreateLineBrush(const REAL *from, const REAL *to, DWORD first, DWORD last, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateLineBrushI(const int *from, const int *to, DWORD first, DWORD last, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateLineBrushFromRect(const REAL *rect, DWORD first, DWORD last, int mode, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateLineBrushFromRectI(const int *rect, DWORD first, DWORD last, int mode, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateLineBrushFromRectWithAngle(const REAL *rect, DWORD first, DWORD last, REAL angle, BOOL scalable, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateLineBrushFromRectWithAngleI(const int *rect, DWORD first, DWORD last, REAL angle, BOOL scalable, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetLineColors(GPOBJ brush, DWORD first, DWORD last);
IMPORT DWORD WINAPI GdipGetLineColors(GPOBJ brush, DWORD *colors);
IMPORT DWORD WINAPI GdipGetLineRect(GPOBJ brush, REAL *rect);
IMPORT DWORD WINAPI GdipGetLineRectI(GPOBJ brush, int *rect);
IMPORT DWORD WINAPI GdipSetLineGammaCorrection(GPOBJ brush, BOOL gamma);
IMPORT DWORD WINAPI GdipGetLineGammaCorrection(GPOBJ brush, BOOL *gamma);
IMPORT DWORD WINAPI GdipGetLineBlendCount(GPOBJ brush, int *count);
IMPORT DWORD WINAPI GdipGetLineBlend(GPOBJ brush, REAL *factors, REAL *places, int count);
IMPORT DWORD WINAPI GdipSetLineBlend(GPOBJ brush, const REAL *factors, const REAL *places, int count);
IMPORT DWORD WINAPI GdipGetLinePresetBlendCount(GPOBJ brush, int *count);
IMPORT DWORD WINAPI GdipGetLinePresetBlend(GPOBJ brush, DWORD *colors, REAL *places, int count);
IMPORT DWORD WINAPI GdipSetLinePresetBlend(GPOBJ brush, const DWORD *colors, const REAL *places, int count);
IMPORT DWORD WINAPI GdipSetLineSigmaBlend(GPOBJ brush, REAL focus, REAL scale);
IMPORT DWORD WINAPI GdipSetLineLinearBlend(GPOBJ brush, REAL focus, REAL scale);
IMPORT DWORD WINAPI GdipSetLineWrapMode(GPOBJ brush, int wrap);
IMPORT DWORD WINAPI GdipGetLineWrapMode(GPOBJ brush, int *wrap);
IMPORT DWORD WINAPI GdipGetLineTransform(GPOBJ brush, GPOBJ matrix);
IMPORT DWORD WINAPI GdipSetLineTransform(GPOBJ brush, GPOBJ matrix);
IMPORT DWORD WINAPI GdipResetLineTransform(GPOBJ brush);
IMPORT DWORD WINAPI GdipMultiplyLineTransform(GPOBJ brush, GPOBJ matrix, int order);
IMPORT DWORD WINAPI GdipTranslateLineTransform(GPOBJ brush, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipScaleLineTransform(GPOBJ brush, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipRotateLineTransform(GPOBJ brush, REAL degrees, int order);

#define RED 0xffff0000u
#define BLUE 0x800000ffu
#define NOT_A_NUMBER 0x7fc00000u
#define INFINITY_BITS 0x7f800000u
#define MOST 520u

static REAL factors[MOST];
static REAL places[MOST];

static void clear(void) {
    DWORD i;
    for (i = 0; i < MOST; i++) {
        factors[i] = UNSET;
        places[i] = UNSET;
    }
}

/* 混ぜ方: 数と、書けるだけの係数と位置。色の並びを持つ筆の係数を GdipGetLineBlend で読むと Windows は落ちるので、読まない。 */
static void say_blends(GPOBJ brush) {
    int count = 0;
    int colors = 0;
    DWORD status;
    GdipGetLinePresetBlendCount(brush, &colors);
    count = (int)UNSET;
    status = GdipGetLineBlendCount(brush, &count);
    say(" b");
    say_dec(status);
    say(":");
    say_hex((DWORD)count);
    if (status == 0 && colors <= 0 && count > 0 && count <= (int)MOST) {
        clear();
        say(" ");
        say_dec(GdipGetLineBlend(brush, factors, places, count));
        say_words(factors, (DWORD)count);
        say(" /");
        say_words(places, (DWORD)count);
    }
    count = (int)UNSET;
    status = GdipGetLinePresetBlendCount(brush, &count);
    say(" c");
    say_dec(status);
    say(":");
    say_hex((DWORD)count);
    if (status == 0 && count > 0 && count <= (int)MOST) {
        clear();
        say(" ");
        say_dec(GdipGetLinePresetBlend(brush, factors, places, count));
        say_words(factors, (DWORD)count);
        say(" /");
        say_words(places, (DWORD)count);
    }
}

static GPOBJ plain(void) {
    static const REAL RECT_AT[4] = {0x41200000, 0x41a00000, 0x41f00000, 0x42200000};
    GPOBJ brush = NULL;
    GdipCreateLineBrushFromRect(RECT_AT, RED, BLUE, 0, 0, &brush);
    return brush;
}

#endif
