/*
 * GDI+ の線のグラデーションの筆 (GpLineGradient) の格子。
 *
 * 二点・長方形と向き・長方形と角から作った筆の長方形と行列、色・ガンマ・繰り返し、行列の変え方、
 * NULL と正しくない引数を書く。混ぜ方の格子は guest/gdipblend.c にある。値は全て REAL のビット列。
 *
 * 種類の違う筆へ呼ぶと Windows は筆の外を読み書きして落ちるので、呼ばない。
 */
#include "gdipline.h"

static GPOBJ probe_matrix;

/* 行列。 */
static void say_transform(GPOBJ brush) {
    REAL elements[6];
    DWORD i;
    for (i = 0; i < 6; i++) {
        elements[i] = UNSET;
    }
    say(" m");
    say_dec(GdipGetLineTransform(brush, probe_matrix));
    say(":");
    GdipGetMatrixElements(probe_matrix, elements);
    say_words(elements, 6);
}

/* 長方形と行列。 */
static void say_shape(GPOBJ brush) {
    REAL rect[4] = {UNSET, UNSET, UNSET, UNSET};
    say(" r");
    say_dec(GdipGetLineRect(brush, rect));
    say(":");
    say_words(rect, 4);
    say_transform(brush);
}

static void say_all(GPOBJ brush) {
    DWORD words[4] = {UNSET, UNSET, UNSET, UNSET};
    int value = (int)UNSET;
    say_shape(brush);
    say(" i");
    say_dec(GdipGetLineRectI(brush, (int *)words));
    say(":");
    say_words(words, 4);
    say(" k");
    say_dec(GdipGetLineColors(brush, words));
    say(":");
    say_words(words, 2);
    say(" g");
    say_dec(GdipGetLineGammaCorrection(brush, &value));
    say(":");
    say_hex((DWORD)value);
    value = (int)UNSET;
    say(" w");
    say_dec(GdipGetLineWrapMode(brush, &value));
    say(":");
    say_hex((DWORD)value);
    value = (int)UNSET;
    say(" t");
    say_dec(GdipGetBrushType(brush, &value));
    say(":");
    say_hex((DWORD)value);
    say_blends(brush);
}

/* 作った筆の状態と中身を書いて消す。 */
static void made(DWORD status, GPOBJ brush, BOOL all) {
    say("=");
    say_status(status);
    if (brush == NULL || brush == (GPOBJ)UNSET) {
        say(brush == NULL ? " null" : " unset");
    } else {
        if (all) {
            say_all(brush);
        } else {
            say_shape(brush);
        }
        GdipDeleteBrush(brush);
        SetLastError(MARK);
    }
    end_line();
}

static void gradient(const REAL *points, int wrap, BOOL all) {
    GPOBJ brush = (GPOBJ)UNSET;
    DWORD status = GdipCreateLineBrush(points, points + 2, RED, BLUE, wrap, &brush);
    say("line");
    say_words(points, 4);
    say(" ");
    say_hex((DWORD)wrap);
    made(status, brush, all);
}

static void gradient_i(const int *points, int wrap, BOOL all) {
    GPOBJ brush = (GPOBJ)UNSET;
    DWORD status = GdipCreateLineBrushI(points, points + 2, RED, BLUE, wrap, &brush);
    say("line_i");
    say_words((const DWORD *)points, 4);
    say(" ");
    say_hex((DWORD)wrap);
    made(status, brush, all);
}

static const int WRAPS[8] = {0, 1, 2, 3, 4, 5, -1, 0x7fffffff};

static void from_points(void) {
    static const REAL POINTS[57][4] = {
        {0, 0, 0x42c80000, 0},                          /* 横 */
        {0, 0, 0, 0x42c80000},                          /* 縦 */
        {0x42c80000, 0, 0, 0},
        {0, 0x42c80000, 0, 0},
        {ONE, ONE, 0x42c80000, 0x42c80000},             /* 斜め */
        {0x42c80000, ONE, ONE, 0x42c80000},
        {0x42c80000, 0x42c80000, ONE, ONE},
        {ONE, 0x42c80000, 0x42c80000, ONE},
        {0, 0, 0x42c80000, 0x41200000},
        {0, 0, 0x41200000, 0x42c80000},
        {0x41200000, 0x41a00000, 0x41200000, 0x41a00000}, /* 同じ点 */
        {0, 0, 0x80000000, 0},                          /* 0 と -0 */
        {0x41200000, 0x41a00000, 0x41200001, 0x41a00000}, /* 隣の値 */
        {0x41200000, 0x41a00000, 0x41200008, 0x41a00000},
        {0x41200000, 0x41a00000, 0x4120000b, 0x42200000}, /* 許容 0x35a00000 の前後 */
        {0x41200000, 0x41a00000, 0x4120000c, 0x42200000},
        {0x41200000, 0x41a00000, 0x4120000d, 0x42200000},
        {0x41200000, 0x41a00000, 0x4120000e, 0x42200000},
        {0x41200000, 0x41a00000, 0x42200000, 0x41a00006},
        {0x41200000, 0x41a00000, 0x42200000, 0x41a00007},
        {0x35000000, 0, 0, ONE},                        /* 終わりが 0 なら割らない */
        {0x359fffff, 0, 0, ONE},
        {0x35a00000, 0, 0, ONE},
        {0, 0x359fffff, ONE, 0},
        {0, 0x35a00000, ONE, 0},
        {0x4b800000, 0x4b800000, 0x4b800002, 0x4b800008},
        {0x33800000, 0x33800000, 0, 0},                 /* 小さい長方形 */
        {0x3a000000, 0x3a000000, 0, 0},
        {NOT_A_NUMBER, 0, ONE, ONE},
        {0, ONE, NOT_A_NUMBER, NOT_A_NUMBER},
        {INFINITY_BITS, 0, 0, ONE},
        {0, 0, INFINITY_BITS, INFINITY_BITS},
        {0xff7fffff, 0, 0x7f7fffff, 0},
        {0x60000000, 0x60000000, 0xe0000000, 0},
        {0x41200000, 0x41a00000, 0x4120000b, 0x41a00000}, /* 近い点の前後 */
        {0x41200000, 0x41a00000, 0x4120000c, 0x41a00000},
        {0x41200000, 0x41a00000, 0x4120000d, 0x41a00000},
        {0x41200000, 0x41a00000, 0x4120000e, 0x41a00000},
        {0x41200000, 0x41a00000, 0x4120000c, 0x41a00006},
        {0x41200000, 0x41a00000, 0x4120000c, 0x41a00007},
        {0x41200000, 0, 0x41200000, 0x35000000},
        {0x41200000, 0, 0x41200000, 0x33000000},
        {0x41200000, 0x35000000, 0x41200000, 0},
        {0x41200000, 0x35800000, 0x41200000, 0},
        {0x41200000, 0x36000000, 0x41200000, 0},
        {0, 0, 0x33000000, 0},
        {0, 0, 0x35000000, 0},
        {0x35000000, 0, 0, 0},
        {0x35a00000, 0, 0, 0},
        {0x35000000, 0, 0x35000001, 0},
        {0x35000000, 0, 0x35800000, 0},
        {0xc1200000, 0, 0xc1200008, 0},
        {0xc1200000, 0, 0xc1200010, 0},
        {0x4e000000, 0, 0x4e000008, 0},
        {0x4e000000, 0, 0x4e00000c, 0},
        {NOT_A_NUMBER, 0, NOT_A_NUMBER, 0},
        {INFINITY_BITS, 0, INFINITY_BITS, 0},
    };
    static const int WHOLE[12][4] = {
        {0, 0, 100, 0}, {0, 0, 0, 100}, {100, 0, 0, 0}, {0, 100, 0, 0}, {1, 1, 100, 100}, {7, -3, -20, 41},
        {5, 5, 5, 5}, {16777216, 0, 16777217, 0}, {16777217, 0, 16777219, 1}, {2147483647, 0, -2147483647 - 1, 1}, {3, 0, 4, 1000}, {-1, -1, 0, 0},
    };
    REAL random[4];
    DWORD i;
    DWORD j;
    for (i = 0; i < 57; i++) {
        gradient(POINTS[i], 0, FALSE);
    }
    for (i = 0; i < 80; i++) {
        for (j = 0; j < 4; j++) {
            random[j] = random_real(i < 60 ? 124 : 100, i < 60 ? 136 : 150);
        }
        gradient(random, 0, FALSE);
    }
    for (i = 0; i < 40; i++) {                          /* 隣り合う点 */
        random[0] = random_real(120, 140);
        random[1] = random_real(120, 140);
        random[2] = random[0] + (random_real(1, 2) >> 5 & 15u);
        random[3] = random[1] + (random_real(1, 2) >> 9 & 15u);
        gradient(random, 0, FALSE);
    }
    for (i = 0; i < 12; i++) {
        gradient_i(WHOLE[i], 0, FALSE);
    }
    for (i = 0; i < 8; i++) {
        gradient(POINTS[8], WRAPS[i], TRUE);
        gradient(POINTS[10], WRAPS[i], TRUE);
        gradient_i(WHOLE[5], WRAPS[i], TRUE);
        gradient_i(WHOLE[6], WRAPS[i], TRUE);
    }
}

#define RECTS 22u
static const REAL RECT[RECTS][4] = {
    {0, 0, ONE, ONE},
    {0, 0, 0x42c80000, 0x41200000},
    {0x41200000, 0x41a00000, 0x41f00000, 0x42200000},
    {0xc1200000, 0x3dcccccd, 0x40490fdb, 0x402df854},
    {0x41200000, 0x41a00000, 0xc1f00000, 0x42200000},   /* 負の幅 */
    {0x41200000, 0x41a00000, 0x41f00000, 0xc2200000},
    {0x41200000, 0x41a00000, 0xc1f00000, 0xc2200000},
    {0, 0, 0, ONE},
    {0, 0, ONE, 0},
    {0, 0, 0, 0},
    {0, 0, 0x33ffffff, ONE},
    {0, 0, 0x34000000, ONE},
    {0, 0, 0x34000001, ONE},
    {0, 0, 0x3a000000, 0x39800000},
    {0, 0, 0x39ffffff, 0x3a000000},
    {0x44800000, 0x44800000, 0x3a000000, ONE},
    {NOT_A_NUMBER, 0, ONE, ONE},
    {0, 0, NOT_A_NUMBER, ONE},
    {0, 0, ONE, NOT_A_NUMBER},
    {0, 0, INFINITY_BITS, ONE},
    {INFINITY_BITS, 0, ONE, ONE},
    {0, 0, 0x7f7fffff, 0x7f7fffff},
};
static const int RECT_I[6][4] = {{0, 0, 100, 10}, {-5, 7, 16777217, 3}, {1, 2, 0, 4}, {1, 2, 4, 0}, {1, 2, -4, 5}, {2147483647, 0, 1, 1}};

static void with_mode(const REAL *rect, int mode, int wrap, BOOL all) {
    GPOBJ brush = (GPOBJ)UNSET;
    DWORD status = GdipCreateLineBrushFromRect(rect, RED, BLUE, mode, wrap, &brush);
    say("mode");
    say_words(rect, 4);
    say(" ");
    say_hex((DWORD)mode);
    say(" ");
    say_hex((DWORD)wrap);
    made(status, brush, all);
}

static void with_mode_i(const int *rect, int mode, int wrap, BOOL all) {
    GPOBJ brush = (GPOBJ)UNSET;
    DWORD status = GdipCreateLineBrushFromRectI(rect, RED, BLUE, mode, wrap, &brush);
    say("mode_i");
    say_words((const DWORD *)rect, 4);
    say(" ");
    say_hex((DWORD)mode);
    say(" ");
    say_hex((DWORD)wrap);
    made(status, brush, all);
}

static void with_angle(const REAL *rect, REAL angle, BOOL scalable, int wrap, BOOL all) {
    GPOBJ brush = (GPOBJ)UNSET;
    DWORD status = GdipCreateLineBrushFromRectWithAngle(rect, RED, BLUE, angle, scalable, wrap, &brush);
    say("angle");
    say_words(rect, 4);
    say(" ");
    say_hex(angle);
    say(" ");
    say_hex((DWORD)scalable);
    say(" ");
    say_hex((DWORD)wrap);
    made(status, brush, all);
}

static void with_angle_i(const int *rect, REAL angle, BOOL scalable, int wrap, BOOL all) {
    GPOBJ brush = (GPOBJ)UNSET;
    DWORD status = GdipCreateLineBrushFromRectWithAngleI(rect, RED, BLUE, angle, scalable, wrap, &brush);
    say("angle_i");
    say_words((const DWORD *)rect, 4);
    say(" ");
    say_hex(angle);
    say(" ");
    say_hex((DWORD)scalable);
    say(" ");
    say_hex((DWORD)wrap);
    made(status, brush, all);
}

/* 大きい角。360 で割った商が INT に入らないと Windows は大きいまま sin と cos に渡す。 */
#define FAR_ANGLES 48u
static const REAL FAR_ANGLE[FAR_ANGLES] = {
    0x51b40000, 0x52340000, 0x52b40000, 0x53340000, 0x53b40000, 0x54340000, 0x54b40000, 0x55340000,
    0x55b40000, 0x56340000, 0x56b40000, 0x57340000, 0x57b40000, 0x58340000, 0x58b40000, 0x59340000,
    0x59b40000, 0x5a340000, 0x5ab40000, 0x5b340000, 0x5bb40000, 0x5c340000, 0x5cb40000, 0x5d340000,
    0x5db40000, 0x5e340000, 0x5eb40000, 0x5f340000, 0x5fb40000, 0x60340000, 0xd4b40000, 0xd8b40000,
    0xdbb40000, 0x4b1f8fb2, 0x4bc944d3, 0x5361972c, 0x5398348d, 0x4b189680, 0x4cbebc20, 0x4e6e6b28,
    0x501502f9, 0x51ba43b7, 0x5330f388, 0x53359b9f, 0x5368d4a5, 0x551184e7, 0xce6e6b28, 0xd368d4a5,
};
/* 整数にすると丸まる長方形。 */
static const REAL ROUNDED[6][4] = {
    {0x3f000000, 0x3fc00000, 0x40200000, 0x3effffff},
    {0xbf000000, 0xbfc00000, 0x40200000, 0x3f000001},
    {0xbf000001, 0xc0200000, 0x4effffff, 0x4b000001},
    {0x4f000000, 0xcf000000, 0x40000000, 0x40000000},
    {0xcf000001, 0x7149f2ca, 0x4f000000, 0x3f000000},
    {NOT_A_NUMBER, INFINITY_BITS, 0x5f000000, 0x40400000},
};

static void from_rects(void) {
    static const REAL ANGLES[22] = {
        0,          0x41f00000, 0x42340000, 0x42b3ffff, 0x42b40000, 0x42b40001, 0x43070000, 0x43340000, 0x43610000, 0x43870000, 0x439d8000,
        0x43b40000, 0x43b40001, 0xc1f00000, 0xc3870000, 0x44870000, 0x3f800000, 0x80000000, NOT_A_NUMBER,        INFINITY_BITS,   0x5f000000, 0x7149f2ca,
    };
    DWORD i;
    DWORD j;
    for (i = 0; i < RECTS; i++) {
        int mode;
        for (mode = 0; mode < 4; mode++) {
            with_mode(RECT[i], mode, 0, FALSE);
        }
        for (j = 0; j < 22; j++) {
            if (i < 7 || j == 1 || j == 4) {
                with_angle(RECT[i], ANGLES[j], FALSE, 0, FALSE);
                with_angle(RECT[i], ANGLES[j], TRUE, 0, FALSE);
            }
        }
    }
    for (i = 0; i < FAR_ANGLES; i++) {
        with_angle(RECT[0], FAR_ANGLE[i], FALSE, 0, FALSE);
    }
    for (i = 0; i < 6; i++) {
        with_mode(ROUNDED[i], 0, 0, TRUE);
    }
    for (i = 0; i < 60; i++) {
        REAL rect[4];
        REAL angle = random_real(125, 135);
        for (j = 0; j < 4; j++) {
            rect[j] = random_real(124, 136) & (j < 2 ? 0xffffffffu : 0x7fffffffu);
        }
        with_angle(rect, angle, FALSE, 0, FALSE);
        with_angle(rect, angle, TRUE, 0, FALSE);
        with_mode(rect, (int)(i & 3u), 0, FALSE);
    }
    for (i = 0; i < 6; i++) {
        with_mode_i(RECT_I[i], 2, 0, FALSE);
        with_angle_i(RECT_I[i], 0x41f00000, FALSE, 0, FALSE);
        with_angle_i(RECT_I[i], 0x41f00000, TRUE, 0, FALSE);
    }
    for (i = 0; i < 8; i++) {
        with_mode(RECT[2], 1, WRAPS[i], TRUE);
        with_mode(RECT[7], 1, WRAPS[i], TRUE);
        with_mode_i(RECT_I[0], 1, WRAPS[i], TRUE);
        with_mode_i(RECT_I[2], 1, WRAPS[i], TRUE);
        with_angle(RECT[2], ONE, 2, WRAPS[i], TRUE);
        with_angle(RECT[7], ONE, FALSE, WRAPS[i], TRUE);
        with_angle_i(RECT_I[0], ONE, -1, WRAPS[i], TRUE);
        with_angle_i(RECT_I[2], ONE, FALSE, WRAPS[i], TRUE);
        if (WRAPS[i] > 3 || WRAPS[i] < 0) {
            with_mode(RECT[2], WRAPS[i], 0, FALSE);
            with_mode(RECT[2], WRAPS[i], 4, FALSE);
            with_mode(RECT[7], WRAPS[i], 0, FALSE);
            with_mode_i(RECT_I[0], WRAPS[i], 0, FALSE);
        }
    }
}

static void shown(const char *name, GPOBJ brush) {
    say(name);
    say("=");
    say_all(brush);
    end_line();
}

static void values(void) {
    static const DWORD GAMMA[5] = {0, 1, 2, 0xffffffff, 0};
    GPOBJ brush = plain();
    DWORD i;
    refused("colors", GdipSetLineColors(brush, 0x12345678, 0x00abcdef));
    shown("colors.set", brush);
    for (i = 0; i < 5; i++) {
        refused("gamma", GdipSetLineGammaCorrection(brush, (BOOL)GAMMA[i]));
        shown("gamma.set", brush);
    }
    for (i = 0; i < 8; i++) {
        refused("wrap", GdipSetLineWrapMode(brush, WRAPS[i]));
        shown("wrap.set", brush);
    }
    GdipDeleteBrush(brush);
}

/* 行列を変える関数。 */
static void transforms(void) {
    static const REAL PAIRS[4][2] = {{0x40600000, 0xbf000000}, {0x3dcccccd, 0x42f6e979}, {0, 0}, {0xbf800000, NOT_A_NUMBER}};
    static const int ORDERS[5] = {0, 1, 2, -1, 0x100};
    GPOBJ brush = NULL;
    GPOBJ matrix = NULL;
    GPOBJ flat = NULL;
    GPOBJ other = NULL;
    DWORD i;
    DWORD j;
    GdipCreateLineBrushFromRectWithAngle(RECT[2], RED, BLUE, 0x41f00000, FALSE, 0, &brush);
    GdipCreateMatrix2(0x3f800000, 0x40000000, 0x40400000, 0x40800000, 0x40a00000, 0x40c00000, &matrix);
    GdipCreateMatrix2(ONE, ONE, ONE, ONE, 0, 0, &flat);
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 4; j++) {
            say("translate ");
            say_hex((DWORD)ORDERS[i]);
            say(" ");
            say_dec(j);
            say("=");
            say_status(GdipTranslateLineTransform(brush, PAIRS[j][0], PAIRS[j][1], ORDERS[i]));
            say_transform(brush);
            say(" scale ");
            say_status(GdipScaleLineTransform(brush, PAIRS[j][0], PAIRS[j][1], ORDERS[i]));
            say_transform(brush);
            say(" rotate ");
            say_status(GdipRotateLineTransform(brush, PAIRS[j][1], ORDERS[i]));
            say_transform(brush);
            say(" set ");
            say_status(GdipSetLineTransform(brush, matrix));
            say_transform(brush);
            say(" multiply ");
            say_status(GdipMultiplyLineTransform(brush, matrix, ORDERS[i]));
            say_transform(brush);
            end_line();
        }
    }
    GdipCreateMatrix2(ONE, 0, 0x3f000000, ONE, 0x40000000, 0xbf800000, &other);
    for (i = 0; i < 5; i++) {
        GdipSetLineTransform(brush, matrix);
        say("multiply ");
        say_hex((DWORD)ORDERS[i]);
        say("=");
        say_status(GdipMultiplyLineTransform(brush, other, ORDERS[i]));
        say_transform(brush);
        end_line();
    }
    GdipDeleteMatrix(other);
    other = NULL;
    refused("set.flat", GdipSetLineTransform(brush, flat));
    shown("set.flat.after", brush);
    refused("multiply.flat", GdipMultiplyLineTransform(brush, flat, 0));
    shown("multiply.flat.after", brush);
    refused("multiply.null", GdipMultiplyLineTransform(brush, NULL, 0));
    refused("multiply.null_order", GdipMultiplyLineTransform(brush, NULL, 7));
    refused("scale.zero", GdipScaleLineTransform(brush, 0, 0, 0));
    shown("scale.zero.after", brush);
    refused("set.null", GdipSetLineTransform(brush, NULL));
    refused("clone", GdipCloneBrush(brush, &other));
    refused("reset", GdipResetLineTransform(brush));
    shown("reset.after", brush);
    shown("clone.other", other);
    GdipDeleteBrush(brush);
    GdipDeleteBrush(other);
    GdipDeleteMatrix(matrix);
    GdipDeleteMatrix(flat);
}

/* 写しは元の全ての値を持ち、元と別に変わる。 */
static void copies(void) {
    static const DWORD COLORS[3] = {0x11223344, 0xff00ff00, 0x7fffffff};
    static const REAL FACTORS[3] = {0x3f000000, 0, ONE};
    static const REAL PLACES[3] = {0, 0x3f000000, ONE};
    GPOBJ brush = plain();
    GPOBJ other = NULL;
    GdipSetLineColors(brush, 1, 2);
    GdipSetLineGammaCorrection(brush, TRUE);
    GdipSetLineWrapMode(brush, 3);
    GdipTranslateLineTransform(brush, ONE, 0x40000000, 0);
    GdipSetLineBlend(brush, FACTORS, PLACES, 3);
    refused("copy.blend", GdipCloneBrush(brush, &other));
    GdipSetLinePresetBlend(brush, COLORS, PLACES, 3);
    GdipSetLineColors(brush, 3, 4);
    shown("copy.blend.other", other);
    GdipDeleteBrush(other);
    refused("copy.preset", GdipCloneBrush(brush, &other));
    refused("copy.delete", GdipDeleteBrush(brush));
    shown("copy.preset.other", other);
    GdipDeleteBrush(other);
}

/* NULL の筆への答え。 */
static void refusals(void) {
    GPOBJ brush = NULL;
    static const REAL TWO[2] = {0, ONE};
    DWORD words[4] = {UNSET, UNSET, UNSET, UNSET};
    say("null");
    end_line();
    refused("colors.get", GdipGetLineColors(brush, words));
    refused("colors.set", GdipSetLineColors(brush, 1, 2));
    refused("rect.get", GdipGetLineRect(brush, words));
    refused("rect_i.get", GdipGetLineRectI(brush, (int *)words));
    refused("gamma.get", GdipGetLineGammaCorrection(brush, (BOOL *)words));
    refused("gamma.set", GdipSetLineGammaCorrection(brush, TRUE));
    refused("count.get", GdipGetLineBlendCount(brush, (int *)words));
    refused("blend.get", GdipGetLineBlend(brush, words, words, 2));
    refused("blend.set", GdipSetLineBlend(brush, TWO, TWO, 2));
    refused("preset_count.get", GdipGetLinePresetBlendCount(brush, (int *)words));
    refused("preset.get", GdipGetLinePresetBlend(brush, words, words, 2));
    refused("preset.set", GdipSetLinePresetBlend(brush, TWO, TWO, 2));
    refused("sigma.set", GdipSetLineSigmaBlend(brush, 0, 0));
    refused("linear.set", GdipSetLineLinearBlend(brush, 0, 0));
    refused("wrap.get", GdipGetLineWrapMode(brush, (int *)words));
    refused("wrap.set", GdipSetLineWrapMode(brush, 1));
    refused("wrap.clamp", GdipSetLineWrapMode(brush, 4));
    refused("transform.get", GdipGetLineTransform(brush, probe_matrix));
    refused("transform.set", GdipSetLineTransform(brush, probe_matrix));
    refused("transform.reset", GdipResetLineTransform(brush));
    refused("transform.multiply", GdipMultiplyLineTransform(brush, probe_matrix, 0));
    refused("transform.multiply.null", GdipMultiplyLineTransform(brush, NULL, 0));
    refused("transform.translate", GdipTranslateLineTransform(brush, 0, 0, 0));
    refused("transform.scale", GdipScaleLineTransform(brush, ONE, ONE, 0));
    refused("transform.rotate", GdipRotateLineTransform(brush, 0, 0));
    refused("unset", words[0] == UNSET && words[3] == UNSET);
}

static void null_outs(GPOBJ brush) {
    static const REAL TWO[2] = {0, ONE};
    REAL words[2] = {0, 0};
    say("null_outs");
    end_line();
    refused("colors.null_out", GdipGetLineColors(brush, NULL));
    refused("rect.null_out", GdipGetLineRect(brush, NULL));
    refused("rect_i.null_out", GdipGetLineRectI(brush, NULL));
    refused("gamma.null_out", GdipGetLineGammaCorrection(brush, NULL));
    refused("count.null_out", GdipGetLineBlendCount(brush, NULL));
    refused("blend.null_factors", GdipGetLineBlend(brush, NULL, words, 2));
    refused("blend.null_places", GdipGetLineBlend(brush, words, NULL, 2));
    refused("blend.null_from", GdipSetLineBlend(brush, NULL, TWO, 2));
    refused("blend.null_at", GdipSetLineBlend(brush, TWO, NULL, 2));
    refused("preset_count.null_out", GdipGetLinePresetBlendCount(brush, NULL));
    refused("preset.null_colors", GdipGetLinePresetBlend(brush, NULL, words, 2));
    refused("preset.null_places", GdipGetLinePresetBlend(brush, words, NULL, 2));
    refused("preset.null_from", GdipSetLinePresetBlend(brush, NULL, TWO, 2));
    refused("preset.null_at", GdipSetLinePresetBlend(brush, TWO, NULL, 2));
    refused("wrap.null_out", GdipGetLineWrapMode(brush, NULL));
    refused("transform.null_out", GdipGetLineTransform(brush, NULL));
}

static void makers(const char *when) {
    static const REAL REALS[4] = {0, 0, ONE, ONE};
    static const int WHOLE[4] = {0, 0, 1, 1};
    GPOBJ brush = (GPOBJ)UNSET;
    say(when);
    end_line();
    refused("make.line.null_from", GdipCreateLineBrush(NULL, REALS + 2, 0, 0, 0, &brush));
    refused("make.line.null_to", GdipCreateLineBrush(REALS, NULL, 0, 0, 0, &brush));
    refused("make.line.null_out", GdipCreateLineBrush(REALS, REALS + 2, 0, 0, 0, NULL));
    refused("make.line_i.null_from", GdipCreateLineBrushI(NULL, WHOLE + 2, 0, 0, 0, &brush));
    refused("make.line_i.null_to", GdipCreateLineBrushI(WHOLE, NULL, 0, 0, 0, &brush));
    refused("make.line_i.null_out", GdipCreateLineBrushI(WHOLE, WHOLE + 2, 0, 0, 0, NULL));
    refused("make.mode.null_rect", GdipCreateLineBrushFromRect(NULL, 0, 0, 0, 0, &brush));
    refused("make.mode.null_out", GdipCreateLineBrushFromRect(REALS, 0, 0, 0, 0, NULL));
    refused("make.mode_i.null_rect", GdipCreateLineBrushFromRectI(NULL, 0, 0, 0, 0, &brush));
    refused("make.mode_i.null_out", GdipCreateLineBrushFromRectI(WHOLE, 0, 0, 0, 0, NULL));
    refused("make.angle.null_rect", GdipCreateLineBrushFromRectWithAngle(NULL, 0, 0, 0, FALSE, 0, &brush));
    refused("make.angle.null_out", GdipCreateLineBrushFromRectWithAngle(REALS, 0, 0, 0, FALSE, 0, NULL));
    refused("make.angle_i.null_rect", GdipCreateLineBrushFromRectWithAngleI(NULL, 0, 0, 0, FALSE, 0, &brush));
    refused("make.angle_i.null_out", GdipCreateLineBrushFromRectWithAngleI(WHOLE, 0, 0, 0, FALSE, 0, NULL));
    refused("make.unset", brush == (GPOBJ)UNSET);
}

static void stopped(const char *when) {
    static const REAL REALS[4] = {0, 0, ONE, ONE};
    static const int WHOLE[4] = {0, 0, 1, 1};
    GPOBJ brush = (GPOBJ)UNSET;
    makers(when);
    refused("stopped.line", GdipCreateLineBrush(REALS, REALS + 2, 0, 0, 0, &brush));
    refused("stopped.line_i", GdipCreateLineBrushI(WHOLE, WHOLE + 2, 0, 0, 0, &brush));
    refused("stopped.mode", GdipCreateLineBrushFromRect(REALS, 0, 0, 0, 0, &brush));
    refused("stopped.mode_i", GdipCreateLineBrushFromRectI(WHOLE, 0, 0, 0, 0, &brush));
    refused("stopped.angle", GdipCreateLineBrushFromRectWithAngle(REALS, 0, 0, 0, FALSE, 0, &brush));
    refused("stopped.angle_i", GdipCreateLineBrushFromRectWithAngleI(WHOLE, 0, 0, 0, FALSE, 0, &brush));
    refused("make.unset", brush == (GPOBJ)UNSET);
    refusals();
}

void entry(void) {
    DWORD token;
    GPOBJ brush = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipline: start\r\n");
    SetLastError(MARK);
    stopped("before_startup");
    token = gp_start();
    GdipCreateMatrix2(ONE, 0, 0, ONE, 0, 0, &probe_matrix);
    from_points();
    from_rects();
    values();
    transforms();
    copies();
    makers("running");
    refusals();
    brush = plain();
    null_outs(brush);
    GdipDeleteBrush(brush);
    GdipDeleteMatrix(probe_matrix);
    probe_matrix = NULL;
    GdiplusShutdown(token);
    SetLastError(MARK);
    stopped("after_shutdown");
    say("gdipline: end\r\n");
    gp_flush();
    ExitProcess(42);
}
