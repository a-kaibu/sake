/*
 * GDI+ の道のグラデーションの筆 (GpPathGradient) の格子。
 *
 * 点の並びと道から作った筆の長方形・中心・点の数・色・ガンマ・繰り返し・焦点・行列と、それぞれを変えた答え、NULL と正しくない引数を書く。
 * 混ぜ方の格子は guest/gdippgblend.c にある。値は全て REAL のビット列。
 */
#include "gdippgrad.h"

#define MANY 40u

static GPOBJ probe_matrix;
static const int WRAPS[8] = {0, 1, 2, 3, 4, 5, -1, 0x7fffffff};

/* 行列。 */
static void say_transform(GPOBJ brush) {
    REAL elements[6];
    DWORD i;
    for (i = 0; i < 6; i++) {
        elements[i] = UNSET;
    }
    say(" m");
    say_dec(GdipGetPathGradientTransform(brush, probe_matrix));
    say(":");
    GdipGetMatrixElements(probe_matrix, elements);
    say_words(elements, 6);
}

/* 囲む色。数は色の溜めの長さとして渡す。 */
static void say_surround(GPOBJ brush, int room) {
    DWORD colors[MANY];
    DWORD status;
    int count = room;
    DWORD i;
    for (i = 0; i < MANY; i++) {
        colors[i] = UNSET;
    }
    status = GdipGetPathGradientSurroundColorsWithCount(brush, colors, &count);
    say(" s");
    say_dec(status);
    say(":");
    say_hex((DWORD)count);
    say_words(colors, (DWORD)(room < 0 ? 0 : room > (int)MANY ? (int)MANY : room));
}

/* 長方形・中心・点の数・囲む色。 */
static void say_shape(GPOBJ brush) {
    DWORD words[4] = {UNSET, UNSET, UNSET, UNSET};
    int count = 0;
    say(" r");
    say_dec(GdipGetPathGradientRect(brush, words));
    say(":");
    say_words(words, 4);
    words[0] = UNSET;
    words[1] = UNSET;
    say(" p");
    say_dec(GdipGetPathGradientCenterPoint(brush, words));
    say(":");
    say_words(words, 2);
    say(" n");
    say_dec(GdipGetPathGradientPointCount(brush, &count));
    say(":");
    say_hex((DWORD)count);
}

static void say_all(GPOBJ brush) {
    DWORD words[4] = {UNSET, UNSET, UNSET, UNSET};
    int value = (int)UNSET;
    say_shape(brush);
    say(" i");
    say_dec(GdipGetPathGradientRectI(brush, (int *)words));
    say(":");
    say_words(words, 4);
    say(" j");
    say_dec(GdipGetPathGradientCenterPointI(brush, (int *)words));
    say(":");
    say_words(words, 2);
    say(" u");
    say_dec(GdipGetPathGradientSurroundColorCount(brush, &value));
    say(":");
    say_hex((DWORD)value);
    say_surround(brush, value);
    say(" k");
    say_dec(GdipGetPathGradientCenterColor(brush, words));
    say(":");
    say_words(words, 1);
    value = (int)UNSET;
    say(" g");
    say_dec(GdipGetPathGradientGammaCorrection(brush, &value));
    say(":");
    say_hex((DWORD)value);
    value = (int)UNSET;
    say(" w");
    say_dec(GdipGetPathGradientWrapMode(brush, &value));
    say(":");
    say_hex((DWORD)value);
    words[0] = UNSET;
    words[1] = UNSET;
    say(" f");
    say_dec(GdipGetPathGradientFocusScales(brush, words, words + 1));
    say(":");
    say_words(words, 2);
    value = (int)UNSET;
    say(" t");
    say_dec(GdipGetBrushType(brush, &value));
    say(":");
    say_hex((DWORD)value);
    say_transform(brush);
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

static void gradient(const REAL *points, int count, int wrap, BOOL all) {
    GPOBJ brush = (GPOBJ)UNSET;
    DWORD status = GdipCreatePathGradient(points, count, wrap, &brush);
    say("points ");
    say_hex((DWORD)count);
    say(" ");
    say_hex((DWORD)wrap);
    say_words(points, count < 0 ? 0 : (DWORD)count * 2);
    made(status, brush, all);
}

static void gradient_i(const int *points, int count, int wrap, BOOL all) {
    GPOBJ brush = (GPOBJ)UNSET;
    DWORD status = GdipCreatePathGradientI(points, count, wrap, &brush);
    say("points_i ");
    say_hex((DWORD)count);
    say(" ");
    say_hex((DWORD)wrap);
    say_words((const DWORD *)points, count < 0 ? 0 : (DWORD)count * 2);
    made(status, brush, all);
}

#define SHAPES 40u
static const struct {
    int count;
    REAL points[10];
} SHAPE[SHAPES] = {
    {4, {0, 0, 0x42c80000, 0, 0x42c80000, 0x42480000, 0, 0x42480000}},
    {-1, {0}},
    {0, {0}},
    {1, {ONE, ONE}},
    {2, {0, 0, ONE, ONE}},
    {2, {0, 0, ONE, 0}},
    {2, {ONE, ONE, ONE, ONE}},
    {3, {0, 0, 0x41200000, 0, 0, 0x41200000}},
    {3, {0, 0, ONE, ONE, 0x40000000, 0x40000000}},               /* 一直線 */
    {3, {0, 0, ONE, 0, 0x40000000, 0}},
    {3, {0, 0, 0, ONE, 0, 0x40000000}},
    {3, {ONE, ONE, ONE, ONE, ONE, ONE}},
    {4, {0, 0, 0x41200000, 0, 0, 0x41200000, 0, 0}},             /* 終わりが始めと同じ */
    {5, {0, 0, 0x41200000, 0, 0x41200000, 0x41200000, 0, 0x41200000, 0, 0}},
    {5, {0, 0, 0x41200000, 0, 0x41200000, 0x41200000, 0, 0, 0, 0}},
    {5, {0, 0, 0, 0, 0x41200000, 0, 0x41200000, 0, 0, 0x41200000}},
    {3, {0, 0, 0x41200000, 0, 0x80000000, 0x80000000}},
    {4, {0, 0, 0x41200000, 0, 0, 0x41200000, 0x80000000, 0x80000000}},
    {4, {0, 0, 0x41200000, 0, 0, 0x41200000, 0x00000001, 0}},
    {4, {0, 0, 0x41200000, 0, 0, 0x41200000, 0x33ffffff, 0}},
    {4, {0, 0, 0x41200000, 0, 0, 0x41200000, 0x34000000, 0}},
    {3, {0, 0, 0x33ffffff, 0, 0, ONE}},                          /* 幅が 2^-23 の前後 */
    {3, {0, 0, 0x34000000, 0, 0, ONE}},
    {3, {0, 0, 0x34000001, 0, 0, ONE}},
    {3, {0, 0, ONE, 0, 0, 0x33ffffff}},
    {3, {0, 0, ONE, 0, 0, 0x34000000}},
    {3, {0, 0, 0x34000001, 0, 0, 0x34000001}},
    {3, {0, 0, 0x00000001, 0, 0, 0x00000001}},
    {3, {0x4b800000, 0, 0x4b800001, 0, 0x4b800000, ONE}},
    {3, {NOT_A_NUMBER, 0, ONE, ONE, 0, ONE}},
    {3, {0, 0, ONE, NOT_A_NUMBER, 0, ONE}},
    {3, {0, 0, ONE, 0, NOT_A_NUMBER, 0xffc12345}},
    {3, {NOT_A_NUMBER, NOT_A_NUMBER, NOT_A_NUMBER, NOT_A_NUMBER, NOT_A_NUMBER, NOT_A_NUMBER}},
    {3, {INFINITY_BITS, 0, ONE, ONE, 0, ONE}},
    {3, {0, 0, 0xff800000, 0, INFINITY_BITS, ONE}},
    {3, {0x7f7fffff, 0, 0xff7fffff, 0, 0, 0x7f7fffff}},
    {3, {0x7f7fffff, 0, 0x7f7fffff, ONE, 0, 0x7f7fffff}},
    {5, {0, 0, 0x41200000, 0x41200000, 0x41200000, 0, 0, 0x41200000, 0x40a00000, 0x40a00000}},
    {4, {0xbf000000, 0x3f000000, 0x3fc00000, 0xbfc00000, 0x40200000, 0x3effffff, 0x4b000001, 0x4f000000}},
    {4, {0x3dcccccd, 0x3e4ccccd, 0x40490fdb, 0x402df854, 0xc1200000, 0x3e99999a, 0x3f333333, 0xbfb504f3}},
};

static void from_points(void) {
    static const int WHOLE[6][8] = {
        {0, 0, 10, 0, 10, 10, 0, 10}, {1, 1, 1, 1, 1, 1, 1, 1}, {0, 0, 10, 0, 20, 0, 0, 0},
        {16777217, 0, 16777216, 1, 16777219, 5, 0, -7}, {2147483647, 0, -2147483647 - 1, 1, 0, 2147483647, 5, 5}, {3, -4, 5, 17, -9, 2, 3, -4},
    };
    REAL random[24];
    DWORD i;
    DWORD j;
    for (i = 0; i < SHAPES; i++) {
        gradient(SHAPE[i].points, SHAPE[i].count, 0, TRUE);
    }
    for (i = 0; i < 100; i++) {
        int count = 2 + (int)(i % 11);
        for (j = 0; j < 24; j++) {
            random[j] = random_real(i < 60 ? 124 : 110, i < 60 ? 136 : 150);
        }
        gradient(random, count, 0, FALSE);
    }
    for (i = 0; i < 6; i++) {
        gradient_i(WHOLE[i], 4, 0, TRUE);
    }
    for (i = 0; i < 4; i++) {
        gradient_i(WHOLE[0], (int)i - 1, 0, FALSE);
    }
    for (i = 0; i < 8; i++) {
        gradient(SHAPE[0].points, 4, WRAPS[i], TRUE);
        gradient(SHAPE[6].points, 2, WRAPS[i], FALSE);
        gradient(SHAPE[3].points, 1, WRAPS[i], FALSE);
        gradient_i(WHOLE[0], 4, WRAPS[i], TRUE);
        gradient_i(WHOLE[1], 4, WRAPS[i], FALSE);
    }
}

/* 長方形の縁に NaN と -0 が残る場所。印のある横か縦の座標を NaN か -0 に替えた点の並び。 */
static void edges(void) {
    static const REAL VALUES[3][5] = {
        {ONE, 0x40000000, 0x40400000, 0x40800000, 0x40a00000},
        {0x40a00000, 0x40800000, 0x40400000, 0x40000000, ONE},
        {0, 0, 0, 0, ONE},
    };
    REAL points[10];
    int count;
    DWORD marks;
    DWORD i;
    DWORD j;
    for (count = 2; count < 6; count++) {
        for (marks = 1; marks < 1u << count; marks++) {
            for (i = 0; i < 3; i++) {
                for (j = 0; j < (DWORD)count; j++) {
                    REAL marked = i == 2 ? 0x80000000u : 0x7fc00000u + j;
                    REAL plain_value = i == 2 && j + 1 == (DWORD)count ? ONE : VALUES[i][j];
                    points[2 * j] = marks >> j & 1u ? marked : plain_value;
                    points[2 * j + 1] = j & 1u ? ONE : 0;
                }
                gradient(points, count, 0, FALSE);
                for (j = 0; j < (DWORD)count; j++) {
                    REAL across = points[2 * j];
                    points[2 * j] = points[2 * j + 1];
                    points[2 * j + 1] = across;
                }
                gradient(points, count, 0, FALSE);
            }
        }
    }
}

/* 道から作る。道の後で変わらないように、作ってから道を消す。 */
static void of_path(const char *name, GPOBJ path) {
    GPOBJ brush = (GPOBJ)UNSET;
    DWORD status;
    int count = 0;
    GdipGetPointCount(path, &count);
    status = GdipCreatePathGradientFromPath(path, &brush);
    GdipDeletePath(path);
    say("path ");
    say(name);
    say(" ");
    say_hex((DWORD)count);
    made(status, brush, TRUE);
}

static void from_paths(void) {
    static const REAL POINTS[20] = {
        0, 0, 0x41200000, 0, 0x41a00000, 0x41200000, 0, 0x41f00000,
        0x42480000, 0x42480000, 0x42700000, 0x42480000, 0x42700000, 0x42a00000, 0x42480000, 0x42480000, 0x42c80000, 0, 0, 0,
    };
    static const struct {
        const char *name;
        int count;
        unsigned char types[10];
    } TYPES[12] = {
        {"open", 4, {0, 1, 1, 1}},
        {"closed", 4, {0, 1, 1, 0x81}},
        {"curve", 4, {0, 3, 3, 3}},
        {"closed_curve", 4, {0, 3, 3, 0x83}},
        {"mixed", 7, {0, 1, 1, 1, 3, 3, 3}},
        {"two", 8, {0, 1, 1, 0x81, 0, 1, 1, 1}},
        {"two_curves", 8, {0, 3, 3, 0x83, 0, 3, 3, 3}},
        {"one", 1, {0}},
        {"line", 2, {0, 1}},
        {"marked", 4, {0, 1, 0x21, 0x11}},
        {"three", 3, {0, 1, 1}},
        {"last_same", 10, {0, 1, 1, 1, 1, 1, 1, 1, 1, 1}},
    };
    static const REAL SIZES[7] = {0x3f000000, ONE, 0x41200000, 0x42c80000, 0x447a0000, 0x3dcccccd, 0x49742400};
    GPOBJ path = NULL;
    DWORD i;
    GdipCreatePath(0, &path);
    of_path("empty", path);
    for (i = 0; i < 12; i++) {
        path = NULL;
        GdipCreatePath2(POINTS, TYPES[i].types, TYPES[i].count, (int)(i & 1u), &path);
        of_path(TYPES[i].name, path);
    }
    for (i = 0; i < 7; i++) {
        path = NULL;
        GdipCreatePath(1, &path);
        GdipAddPathEllipse(path, ONE, 0x40000000, SIZES[i], SIZES[i] - 0x00400000u);
        of_path("ellipse", path);
    }
    path = NULL;
    GdipCreatePath(0, &path);
    GdipAddPathRectangle(path, ONE, 0x40000000, 0x40400000, 0x40800000);
    of_path("rectangle", path);
    path = NULL;
    GdipCreatePath(0, &path);
    GdipAddPathRectangle(path, ONE, 0x40000000, 0x40400000, 0x40800000);
    GdipAddPathRectangle(path, 0x41200000, 0x40000000, 0x40400000, 0x40800000);
    of_path("rectangles", path);
}

static void shown(const char *name, GPOBJ brush) {
    say(name);
    say("=");
    say_all(brush);
    end_line();
}

static void values(void) {
    static const DWORD GAMMA[5] = {0, 1, 2, 0xffffffff, 0};
    static const REAL CENTERS[8][2] = {
        {ONE, 0x40000000}, {0x3f000000, 0x3effffff}, {0xbf000000, 0xbf000001}, {NOT_A_NUMBER, INFINITY_BITS},
        {0x4f000000, 0xcf000001}, {0x7fa00001, 0xffa00001}, {0x80000000, 0x00000001}, {0x4b000001, 0x4b7fffff},
    };
    static const int WHOLE[3][2] = {{1, 2}, {16777217, -16777219}, {2147483647, -2147483647 - 1}};
    static const DWORD COLORS[8] = {0x11111111, 0x22222222, 0x33333333, 0x44444444, 0x55555555, 0x66666666, 0x77777777, 0x88888888};
    static const DWORD SAME[8] = {5, 5, 5, 5, 5, 5, 5, 5};
    static const DWORD MIXED[5][4] = {{1, 2, 2, 2}, {1, 1, 2, 2}, {1, 1, 1, 2}, {2, 1, 1, 1}, {1, 2, 1, 2}};
    GPOBJ brush = plain();
    DWORD i;
    int count;
    refused("color", GdipSetPathGradientCenterColor(brush, 0x12345678));
    shown("color.set", brush);
    for (i = 0; i < 5; i++) {
        refused("gamma", GdipSetPathGradientGammaCorrection(brush, (BOOL)GAMMA[i]));
        shown("gamma.set", brush);
    }
    for (i = 0; i < 8; i++) {
        refused("wrap", GdipSetPathGradientWrapMode(brush, WRAPS[i]));
        shown("wrap.set", brush);
    }
    for (i = 0; i < 8; i++) {
        refused("center", GdipSetPathGradientCenterPoint(brush, CENTERS[i]));
        shown("center.set", brush);
    }
    for (i = 0; i < 3; i++) {
        refused("center_i", GdipSetPathGradientCenterPointI(brush, WHOLE[i]));
        shown("center_i.set", brush);
    }
    for (i = 0; i < 8; i++) {
        refused("focus", GdipSetPathGradientFocusScales(brush, CENTERS[i][0], CENTERS[i][1]));
        shown("focus.set", brush);
    }
    for (i = 0; i < 2; i++) {
        for (count = -1; count < 7; count++) {
            int given = count;
            DWORD status = GdipSetPathGradientSurroundColorsWithCount(brush, i == 0 ? COLORS : SAME, &given);
            say("surround ");
            say_dec(i);
            say(" ");
            say_hex((DWORD)count);
            say("=");
            say_status(status);
            say(" ");
            say_hex((DWORD)given);
            say_surround(brush, 4);
            say_surround(brush, 6);
            end_line();
        }
    }
    for (i = 0; i < 5; i++) {
        for (count = 1; count < 5; count++) {
            int given = count;
            GdipSetPathGradientSurroundColorsWithCount(brush, MIXED[i], &given);
            say("mixed ");
            say_dec(i);
            say(" ");
            say_hex((DWORD)count);
            say("=");
            say_surround(brush, 4);
            end_line();
        }
    }
    count = 4;
    GdipSetPathGradientSurroundColorsWithCount(brush, COLORS, &count);
    for (count = -1; count < 7; count++) {
        say("surround.room ");
        say_hex((DWORD)count);
        say("=");
        say_surround(brush, count);
        end_line();
    }
    shown("surround.after", brush);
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
    brush = plain();
    GdipRotatePathGradientTransform(brush, 0x41f00000, 0);
    GdipTranslatePathGradientTransform(brush, ONE, 0x40000000, 0);
    GdipCreateMatrix2(0x3f800000, 0x40000000, 0x40400000, 0x40800000, 0x40a00000, 0x40c00000, &matrix);
    GdipCreateMatrix2(ONE, ONE, ONE, ONE, 0, 0, &flat);
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 4; j++) {
            say("translate ");
            say_hex((DWORD)ORDERS[i]);
            say(" ");
            say_dec(j);
            say("=");
            say_status(GdipTranslatePathGradientTransform(brush, PAIRS[j][0], PAIRS[j][1], ORDERS[i]));
            say_transform(brush);
            say(" scale ");
            say_status(GdipScalePathGradientTransform(brush, PAIRS[j][0], PAIRS[j][1], ORDERS[i]));
            say_transform(brush);
            say(" rotate ");
            say_status(GdipRotatePathGradientTransform(brush, PAIRS[j][1], ORDERS[i]));
            say_transform(brush);
            say(" set ");
            say_status(GdipSetPathGradientTransform(brush, matrix));
            say_transform(brush);
            say(" multiply ");
            say_status(GdipMultiplyPathGradientTransform(brush, matrix, ORDERS[i]));
            say_transform(brush);
            end_line();
        }
    }
    GdipCreateMatrix2(ONE, 0, 0x3f000000, ONE, 0x40000000, 0xbf800000, &other);
    for (i = 0; i < 5; i++) {
        GdipSetPathGradientTransform(brush, matrix);
        say("multiply ");
        say_hex((DWORD)ORDERS[i]);
        say("=");
        say_status(GdipMultiplyPathGradientTransform(brush, other, ORDERS[i]));
        say_transform(brush);
        end_line();
    }
    GdipDeleteMatrix(other);
    other = NULL;
    refused("set.flat", GdipSetPathGradientTransform(brush, flat));
    shown("set.flat.after", brush);
    refused("multiply.flat", GdipMultiplyPathGradientTransform(brush, flat, 0));
    shown("multiply.flat.after", brush);
    refused("multiply.null", GdipMultiplyPathGradientTransform(brush, NULL, 0));
    refused("multiply.null_order", GdipMultiplyPathGradientTransform(brush, NULL, 7));
    refused("scale.zero", GdipScalePathGradientTransform(brush, 0, 0, 0));
    shown("scale.zero.after", brush);
    refused("set.null", GdipSetPathGradientTransform(brush, NULL));
    refused("clone", GdipCloneBrush(brush, &other));
    refused("reset", GdipResetPathGradientTransform(brush));
    shown("reset.after", brush);
    shown("clone.other", other);
    GdipDeleteBrush(brush);
    GdipDeleteBrush(other);
    GdipDeleteMatrix(matrix);
    GdipDeleteMatrix(flat);
}

/* 写しは元の全ての値を持ち、元と別に変わる。 */
static void copies(void) {
    static const DWORD COLORS[4] = {0x11223344, 0xff00ff00, 0x7fffffff, 7};
    static const REAL FACTORS[3] = {0x3f000000, 0, ONE};
    static const REAL PLACES[3] = {0, 0x3f000000, ONE};
    static const REAL CENTER[2] = {ONE, 0x40000000};
    GPOBJ brush = plain();
    GPOBJ other = NULL;
    int count = 4;
    GdipSetPathGradientCenterColor(brush, 1);
    GdipSetPathGradientSurroundColorsWithCount(brush, COLORS, &count);
    GdipSetPathGradientGammaCorrection(brush, TRUE);
    GdipSetPathGradientWrapMode(brush, 3);
    GdipSetPathGradientCenterPoint(brush, CENTER);
    GdipSetPathGradientFocusScales(brush, 0x3f000000, 0x3e800000);
    GdipTranslatePathGradientTransform(brush, ONE, 0x40000000, 0);
    GdipSetPathGradientBlend(brush, FACTORS, PLACES, 3);
    refused("copy.blend", GdipCloneBrush(brush, &other));
    GdipSetPathGradientPresetBlend(brush, COLORS, PLACES, 3);
    GdipSetPathGradientCenterColor(brush, 3);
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
    int count = 2;
    say("null");
    end_line();
    refused("color.get", GdipGetPathGradientCenterColor(brush, words));
    refused("color.set", GdipSetPathGradientCenterColor(brush, 1));
    refused("surround.get", GdipGetPathGradientSurroundColorsWithCount(brush, words, &count));
    refused("surround.set", GdipSetPathGradientSurroundColorsWithCount(brush, words, &count));
    refused("path.get", GdipGetPathGradientPath(brush, NULL));
    refused("center.get", GdipGetPathGradientCenterPoint(brush, words));
    refused("center_i.get", GdipGetPathGradientCenterPointI(brush, (int *)words));
    refused("center.set", GdipSetPathGradientCenterPoint(brush, words));
    refused("center_i.set", GdipSetPathGradientCenterPointI(brush, (int *)words));
    refused("rect.get", GdipGetPathGradientRect(brush, words));
    refused("rect_i.get", GdipGetPathGradientRectI(brush, (int *)words));
    refused("points.get", GdipGetPathGradientPointCount(brush, (int *)words));
    refused("surrounds.get", GdipGetPathGradientSurroundColorCount(brush, (int *)words));
    refused("gamma.get", GdipGetPathGradientGammaCorrection(brush, (BOOL *)words));
    refused("gamma.set", GdipSetPathGradientGammaCorrection(brush, TRUE));
    refused("count.get", GdipGetPathGradientBlendCount(brush, (int *)words));
    refused("blend.get", GdipGetPathGradientBlend(brush, words, words, 2));
    refused("blend.set", GdipSetPathGradientBlend(brush, TWO, TWO, 2));
    refused("preset_count.get", GdipGetPathGradientPresetBlendCount(brush, (int *)words));
    refused("preset.get", GdipGetPathGradientPresetBlend(brush, words, words, 2));
    refused("preset.set", GdipSetPathGradientPresetBlend(brush, TWO, TWO, 2));
    refused("sigma.set", GdipSetPathGradientSigmaBlend(brush, 0, 0));
    refused("linear.set", GdipSetPathGradientLinearBlend(brush, 0, 0));
    refused("wrap.get", GdipGetPathGradientWrapMode(brush, (int *)words));
    refused("wrap.set", GdipSetPathGradientWrapMode(brush, 1));
    refused("focus.get", GdipGetPathGradientFocusScales(brush, words, words + 1));
    refused("focus.set", GdipSetPathGradientFocusScales(brush, 0, 0));
    refused("transform.get", GdipGetPathGradientTransform(brush, probe_matrix));
    refused("transform.set", GdipSetPathGradientTransform(brush, probe_matrix));
    refused("transform.reset", GdipResetPathGradientTransform(brush));
    refused("transform.multiply", GdipMultiplyPathGradientTransform(brush, probe_matrix, 0));
    refused("transform.multiply_null", GdipMultiplyPathGradientTransform(brush, NULL, 0));
    refused("transform.translate", GdipTranslatePathGradientTransform(brush, 0, 0, 0));
    refused("transform.scale", GdipScalePathGradientTransform(brush, 0, 0, 0));
    refused("transform.rotate", GdipRotatePathGradientTransform(brush, 0, 0));
    refused("transform.nulls", GdipGetPathGradientTransform(brush, NULL));
    refused("transform.set_nulls", GdipSetPathGradientTransform(brush, NULL));
    refused("focus.nulls", GdipGetPathGradientFocusScales(brush, NULL, NULL));
    refused("surround.set_nulls", GdipSetPathGradientSurroundColorsWithCount(brush, NULL, NULL));
    refused("surround.given_null", GdipSetPathGradientSurroundColorsWithCount(brush, words, NULL));
    refused("preset.nulls", GdipGetPathGradientPresetBlend(brush, NULL, NULL, 2));
    refused("preset.places_null", GdipGetPathGradientPresetBlend(brush, words, NULL, 2));
    refused("preset.few", GdipGetPathGradientPresetBlend(brush, words, words, -1));
    refused("preset.set_nulls", GdipSetPathGradientPresetBlend(brush, NULL, NULL, 2));
    refused("preset.set_at_null", GdipSetPathGradientPresetBlend(brush, TWO, NULL, 2));
    refused("preset.set_few", GdipSetPathGradientPresetBlend(brush, TWO, TWO, -1));
    refused("sigma.outside", GdipSetPathGradientSigmaBlend(brush, 0x40000000, 0));
    refused("wrap.set_other", GdipSetPathGradientWrapMode(brush, 5));
    say("null.words=");
    say_words(words, 4);
    end_line();
}

/* 出力先の NULL への答え。 */
static void null_outs(GPOBJ brush) {
    static const REAL TWO[2] = {0, ONE};
    REAL words[4] = {0, 0, 0, 0};
    GPOBJ path = NULL;
    int count = 4;
    say("null_outs");
    end_line();
    refused("color.null_out", GdipGetPathGradientCenterColor(brush, NULL));
    refused("surround.null_out", GdipGetPathGradientSurroundColorsWithCount(brush, NULL, &count));
    refused("surround.null_from", GdipSetPathGradientSurroundColorsWithCount(brush, NULL, &count));
    refused("surround.null_both", GdipSetPathGradientSurroundColorsWithCount(brush, NULL, NULL));
    refused("center.null_out", GdipGetPathGradientCenterPoint(brush, NULL));
    refused("center_i.null_out", GdipGetPathGradientCenterPointI(brush, NULL));
    refused("center.null_from", GdipSetPathGradientCenterPoint(brush, NULL));
    refused("center_i.null_from", GdipSetPathGradientCenterPointI(brush, NULL));
    refused("rect.null_out", GdipGetPathGradientRect(brush, NULL));
    refused("rect_i.null_out", GdipGetPathGradientRectI(brush, NULL));
    refused("points.null_out", GdipGetPathGradientPointCount(brush, NULL));
    refused("surrounds.null_out", GdipGetPathGradientSurroundColorCount(brush, NULL));
    refused("gamma.null_out", GdipGetPathGradientGammaCorrection(brush, NULL));
    refused("count.null_out", GdipGetPathGradientBlendCount(brush, NULL));
    refused("blend.null_factors", GdipGetPathGradientBlend(brush, NULL, words, 2));
    refused("blend.null_places", GdipGetPathGradientBlend(brush, words, NULL, 2));
    refused("blend.null_from", GdipSetPathGradientBlend(brush, NULL, TWO, 2));
    refused("blend.null_at", GdipSetPathGradientBlend(brush, TWO, NULL, 2));
    refused("preset_count.null_out", GdipGetPathGradientPresetBlendCount(brush, NULL));
    refused("preset.null_colors", GdipGetPathGradientPresetBlend(brush, NULL, words, 2));
    refused("preset.null_places", GdipGetPathGradientPresetBlend(brush, words, NULL, 2));
    refused("preset.nulls_few", GdipGetPathGradientPresetBlend(brush, NULL, NULL, -1));
    refused("preset.null_places_few", GdipGetPathGradientPresetBlend(brush, words, NULL, -1));
    refused("preset.null_places_none", GdipGetPathGradientPresetBlend(brush, words, NULL, 0));
    refused("preset.set_null_at_few", GdipSetPathGradientPresetBlend(brush, TWO, NULL, 0));
    refused("preset.null_from", GdipSetPathGradientPresetBlend(brush, NULL, TWO, 2));
    refused("wrap.null_out", GdipGetPathGradientWrapMode(brush, NULL));
    refused("focus.null_x", GdipGetPathGradientFocusScales(brush, NULL, words));
    refused("focus.null_y", GdipGetPathGradientFocusScales(brush, words, NULL));
    refused("transform.null_out", GdipGetPathGradientTransform(brush, NULL));
    GdipCreatePath(0, &path);
    refused("path.of_brush", GdipGetPathGradientPath(brush, path));
    count = 77;
    GdipGetPointCount(path, &count);
    refused("path.points", (DWORD)count);
    refused("path.null_out", GdipGetPathGradientPath(brush, NULL));
    GdipDeletePath(path);
}

/* 作れなかった関数の状態と、出力先に書いたもの。 */
static void none(const char *name, DWORD status, GPOBJ *made_at) {
    say(name);
    say("=");
    say_status(status);
    say(*made_at == NULL ? " null" : *made_at == (GPOBJ)UNSET ? " unset" : " made");
    end_line();
    *made_at = (GPOBJ)UNSET;
}

static void makers(const char *when) {
    static const REAL REALS[6] = {0, 0, ONE, 0, 0, ONE};
    static const int WHOLE[6] = {0, 0, 1, 0, 0, 1};
    GPOBJ brush = (GPOBJ)UNSET;
    say(when);
    end_line();
    none("make.points.null_from", GdipCreatePathGradient(NULL, 3, 0, &brush), &brush);
    none("make.points.null_none", GdipCreatePathGradient(NULL, 0, 0, &brush), &brush);
    none("make.points.null_out", GdipCreatePathGradient(REALS, 3, 0, NULL), &brush);
    none("make.points_i.null_from", GdipCreatePathGradientI(NULL, 3, 0, &brush), &brush);
    none("make.points_i.null_none", GdipCreatePathGradientI(NULL, 0, 0, &brush), &brush);
    none("make.points_i.null_out", GdipCreatePathGradientI(WHOLE, 3, 0, NULL), &brush);
    none("make.path.null_from", GdipCreatePathGradientFromPath(NULL, &brush), &brush);
    none("make.path.null_out", GdipCreatePathGradientFromPath(NULL, NULL), &brush);
}

static void stopped(const char *when) {
    static const REAL REALS[6] = {0, 0, ONE, 0, 0, ONE};
    static const int WHOLE[6] = {0, 0, 1, 0, 0, 1};
    GPOBJ brush = (GPOBJ)UNSET;
    makers(when);
    none("stopped.points", GdipCreatePathGradient(REALS, 3, 0, &brush), &brush);
    none("stopped.points_i", GdipCreatePathGradientI(WHOLE, 3, 0, &brush), &brush);
    refusals();
}

void entry(void) {
    DWORD token;
    GPOBJ brush = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdippgrad: start\r\n");
    SetLastError(MARK);
    stopped("before_startup");
    token = gp_start();
    GdipCreateMatrix2(ONE, 0, 0, ONE, 0, 0, &probe_matrix);
    from_points();
    edges();
    from_paths();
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
    say("gdippgrad: end\r\n");
    gp_flush();
    ExitProcess(42);
}
