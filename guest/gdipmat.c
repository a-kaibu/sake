/*
 * GDI+ の行列 (GpMatrix) の格子。
 *
 * 選んだ行列と疑似乱数の行列 (MATRICES 個) の全てについて、読み出し・可逆か・逆・恒等か・点とベクトルの変換 (REAL と INT) を、
 * 選んだ相手との積 (前と後ろ) と全ての組の等しいかを、行列ごとに移動・拡大・せん断・回転を書く。続けて、恒等の判定の許容の幅、INT への
 * 丸め、長方形と平行四辺形からの行列、NULL と正しくない引数を書く。値は全て REAL のビット列。
 */
#include "gdiplus.h"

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
IMPORT DWORD WINAPI GdipGetMatrixElements(GPOBJ matrix, REAL *elements);
IMPORT DWORD WINAPI GdipIsMatrixInvertible(GPOBJ matrix, BOOL *answer);
IMPORT DWORD WINAPI GdipIsMatrixIdentity(GPOBJ matrix, BOOL *answer);
IMPORT DWORD WINAPI GdipIsMatrixEqual(GPOBJ matrix, GPOBJ other, BOOL *answer);
#ifndef _WIN64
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

IMPORT DWORD WINAPI GdipRotateMatrix(GPOBJ matrix, float angle, int order);
static DWORD WINAPI bits_GdipRotateMatrix(GPOBJ matrix, REAL angle, int order) {
    return GdipRotateMatrix(matrix, as_float(angle), order);
}
#define GdipRotateMatrix bits_GdipRotateMatrix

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

#define CHOSEN 26u
#define MATRICES 36u
#define POINTS 8u

static REAL cells[MATRICES][6] = {
    {ONE, 0, 0, ONE, 0, 0},                                                         /* 恒等 */
    {ONE, 0, 0, ONE, 0x40600000, 0xc0e80000},                                       /* 移動 3.5, -7.25 */
    {0x40000000, 0, 0, 0xbf000000, 0, 0},                                           /* 拡大 2, -0.5 */
    {0x40400000, 0, 0, 0x3eaaaaab, 0x3dcccccd, 0x41233333},                         /* 拡大と移動 */
    {0x3f4ccccd, 0x3f19999a, 0xbf19999a, 0x3f4ccccd, 0x41200000, 0x41a00000},       /* 回転と移動 */
    {0, ONE, 0xbf800000, 0, 0, 0},                                                  /* 90 度 */
    {0, 0x40000000, 0x40400000, 0, 0x3f000000, 0xbf000000},                         /* 入れ替え */
    {ONE, 0x40000000, 0x40000000, 0x40800000, 0x40a00000, 0x40c00000},              /* 行列式 0 */
    {ONE, 0x40000000, 0x40000000, 0x40800001, 0x40a00000, 0x40c00000},              /* 行列式がほぼ 0 */
    {0, 0, 0, 0, 0, 0},                                                             /* 全て 0 */
    {0x80000000, 0x80000000, 0x80000000, 0x80000000, 0x80000000, 0x80000000},       /* 全て -0 */
    {ONE, 0x80000000, 0x80000000, ONE, 0x80000000, 0x80000000},                     /* -0 のある恒等 */
    {0x7149f2ca, 0x70c9f2ca, 0xf0c9f2ca, 0x7149f2ca, ONE, ONE},                     /* 行列式があふれる */
    {0x1e3ce508, 0, 0, 0x1e3ce508, ONE, ONE},                                       /* 行列式が消える */
    {0x20000000, 0, 0, 0x20000000, 0x40000000, 0x40400000},                         /* 逆が大きい */
    {0x00000001, 0, 0, 0x7f000000, 0, 0},                                           /* 非正規化数 */
    {0x3f800001, 0, 0, 0x3f7fffff, 0, 0},                                           /* 恒等の隣 */
    {ONE, 0x33d6bf95, 0x33d6bf95, ONE, 0, 0},                                       /* 1e-7 のせん断 */
    {ONE, 0x3727c5ac, 0x3727c5ac, ONE, 0x40000000, 0x40400000},                     /* 1e-5 のせん断 */
    {ONE, 0, 0, ONE, 0x33d6bf95, 0x33d6bf95},                                       /* 1e-7 の移動 */
    {ONE, 0x3dcccccd, 0, ONE, 0, 0},                                                /* 片側のせん断 */
    {0x7fc00000, 0, 0, ONE, 0, 0},                                                  /* NaN */
    {ONE, 0, 0, ONE, 0x7f800000, 0},                                                /* 無限の移動 */
    {0x7f800000, 0, 0, ONE, 0, 0},                                                  /* 無限の拡大 */
    {0xbf800000, 0, 0, ONE, 0x42c80000, 0},                                         /* 鏡 */
    {0x40000000, 0x33000000, 0xb3000000, 0x40000000, ONE, 0x40000000},              /* 小さなせん断のある拡大 */
};

static const REAL REAL_POINTS[2 * POINTS] = {
    0, 0, ONE, 0, 0, ONE, 0x40490fdb, 0xc02df854, 0x461c4000, 0xc61c4000, 0x3dcccccd, 0x3e4ccccd, 0x4b800001, 0x4b7fffff, 0x7e967699, 0x80000000,
};
static const int INT_POINTS[2 * POINTS] = {
    0, 0, 1, 0, 0, 1, 7, -3, 10000, -10000, 16777217, -16777217, 2147483647, -2147483647 - 1, -1, 3,
};

static GPOBJ made[MATRICES];

/* ポインタの出力先の始めの値。x64 で下の 4 バイトだけを書けば上が残り、そのポインタを使う呼び出しで分かる。 */
#ifdef _WIN64
#define UNWRITTEN ((GPOBJ)0xffffffff00000000ull)
#else
#define UNWRITTEN NULL
#endif

static void copy(void *to, const void *from, DWORD bytes) {
    DWORD i;
    for (i = 0; i < bytes; i++) {
        ((char *)to)[i] = ((const char *)from)[i];
    }
}

static void say_elements(GPOBJ matrix) {
    REAL got[6];
    DWORD status = GdipGetMatrixElements(matrix, got);
    if (status != 0) {
        say(" get");
        say_status(status);
        return;
    }
    say_words(got, 6);
}

/* `m<番号> <名前>`。 */
static void begin(const char *name, DWORD index) {
    say("m");
    say_dec(index);
    say(" ");
    say(name);
    say("=");
}

static GPOBJ cloned(DWORD index) {
    GPOBJ copy_of = UNWRITTEN;
    GdipCloneMatrix(made[index], &copy_of);
    return copy_of;
}

static void one(DWORD index) {
    GPOBJ matrix;
    BOOL answer;
    REAL points[2 * POINTS];
    int whole[2 * POINTS];
    begin("elements", index);
    say_elements(made[index]);
    end_line();
    begin("invertible", index);
    answer = 0x5555;
    say_status(GdipIsMatrixInvertible(made[index], &answer));
    say_words((DWORD *)&answer, 1);
    end_line();
    begin("identity", index);
    answer = 0x5555;
    say_status(GdipIsMatrixIdentity(made[index], &answer));
    say_words((DWORD *)&answer, 1);
    end_line();
    matrix = cloned(index);
    begin("invert", index);
    say_status(GdipInvertMatrix(matrix));
    say_elements(matrix);
    end_line();
    GdipDeleteMatrix(matrix);
    copy(points, REAL_POINTS, sizeof points);
    begin("points", index);
    say_status(GdipTransformMatrixPoints(made[index], points, POINTS));
    say_words(points, 2 * POINTS);
    end_line();
    copy(points, REAL_POINTS, sizeof points);
    begin("vectors", index);
    say_status(GdipVectorTransformMatrixPoints(made[index], points, POINTS));
    say_words(points, 2 * POINTS);
    end_line();
    copy(whole, INT_POINTS, sizeof whole);
    begin("points_i", index);
    say_status(GdipTransformMatrixPointsI(made[index], whole, POINTS));
    say_words((DWORD *)whole, 2 * POINTS);
    end_line();
    copy(whole, INT_POINTS, sizeof whole);
    begin("vectors_i", index);
    say_status(GdipVectorTransformMatrixPointsI(made[index], whole, POINTS));
    say_words((DWORD *)whole, 2 * POINTS);
    end_line();
}

/* 選んだ相手 (PARTNERS) との積 (order 0 と 1) と、全ての相手と等しいか。 */
static void pairs(DWORD index) {
    static const DWORD PARTNERS[] = {1, 3, 4, 8, 12, 15, 21, 22, 26, 27, 28};
    DWORD at;
    DWORD other;
    int order;
    for (order = 0; order < 2; order++) {
        for (at = 0; at < sizeof PARTNERS / sizeof PARTNERS[0]; at++) {
            GPOBJ matrix = cloned(index);
            other = PARTNERS[at];
            begin(order == 0 ? "prepend" : "append", index);
            say_dec(other);
            say(" ");
            say_status(GdipMultiplyMatrix(matrix, made[other], order));
            say_elements(matrix);
            end_line();
            GdipDeleteMatrix(matrix);
        }
    }
    begin("equal", index);
    for (other = 0; other < MATRICES; other++) {
        BOOL answer = 0x5555;
        DWORD status = GdipIsMatrixEqual(made[index], made[other], &answer);
        say(status == 0 ? (answer == 1 ? "1" : (answer == 0 ? "0" : "?")) : "x");
    }
    end_line();
}

typedef DWORD(WINAPI *TWO)(GPOBJ matrix, REAL x, REAL y, int order);

static void two(const char *name, TWO call, DWORD index) {
    static const REAL PAIRS[4][2] = {{0x40600000, 0xbf000000}, {0x3dcccccd, 0x42f6e979}, {0, 0}, {0xbf800000, 0x3eaaaaab}};
    DWORD pair;
    int order;
    for (order = 0; order < 2; order++) {
        for (pair = 0; pair < 4; pair++) {
            GPOBJ matrix = cloned(index);
            begin(name, index);
            say_dec((DWORD)order);
            say(".");
            say_dec(pair);
            say(" ");
            say_status(call(matrix, PAIRS[pair][0], PAIRS[pair][1], order));
            say_elements(matrix);
            end_line();
            GdipDeleteMatrix(matrix);
        }
    }
}

static void turned(DWORD index) {
    static const REAL ANGLES[5] = {0x41f00000, 0x42b40000, 0xc2340000, 0, 0x42f6e979};
    DWORD at;
    int order;
    for (order = 0; order < 2; order++) {
        for (at = 0; at < 5; at++) {
            GPOBJ matrix = cloned(index);
            begin("rotate", index);
            say_dec((DWORD)order);
            say(".");
            say_dec(at);
            say(" ");
            say_status(GdipRotateMatrix(matrix, ANGLES[at], order));
            say_elements(matrix);
            end_line();
            GdipDeleteMatrix(matrix);
        }
    }
}

/* 恒等の行列を一つの角度だけ回す。 */
static void angle(REAL degrees) {
    GPOBJ matrix = UNWRITTEN;
    GdipCreateMatrix(&matrix);
    say("angle ");
    say_hex(degrees);
    say("=");
    say_status(GdipRotateMatrix(matrix, degrees, 0));
    say_elements(matrix);
    end_line();
    GdipDeleteMatrix(matrix);
}

/* n / 8 の REAL (|n| < 2^24)。 */
static REAL eighths(int n) {
    DWORD size = n < 0 ? (DWORD)-n : (DWORD)n;
    DWORD exponent = 127 + 23 - 3;
    if (size == 0) {
        return 0;
    }
    while (size < 0x800000u) {
        size <<= 1;
        exponent--;
    }
    return (n < 0 ? 0x80000000u : 0) | (exponent << 23) | (size & 0x7fffffu);
}

static void angles(void) {
    int n;
    DWORD i;
    for (n = -5760; n <= 5760; n += 60) {
        angle(eighths(n));
    }
    for (i = 0; i < 300; i++) {
        angle(random_real(110, 140));
    }
    /* 弧度の値が 2^63 の前後と、その先 (FSIN の範囲の外)。 */
    for (i = 0; i < 80; i++) {
        angle(random_real(140, 254));
    }
    angle(0x7f800000);
    angle(0x7fc00000);
    angle(0x7f7fffff);
    angle(0x5f000000);
    angle(0x60000000);
    angle(0x00000001);
}

/* 恒等から一つの要素だけを 2 の冪ずらした行列が恒等とされるか、恒等と等しいとされるか。 */
static void near_identity(void) {
    DWORD element;
    DWORD shift;
    int sign;
    for (element = 0; element < 6; element++) {
        for (sign = 0; sign < 2; sign++) {
            say("near ");
            say_dec(element);
            say(sign == 0 ? "+" : "-");
            say("=");
            for (shift = 8; shift < 30; shift++) {
                REAL now[6] = {ONE, 0, 0, ONE, 0, 0};
                GPOBJ matrix = NULL;
                BOOL same = 0x5555;
                BOOL equal = 0x5555;
                if (element == 0 || element == 3) {
                    /* 1 + 2^-shift と 1 - 2^-shift (表せないほど小さければ隣の値)。 */
                    DWORD step = shift < 23 ? 1u << (23 - shift) : 1u;
                    now[element] = sign == 0 ? ONE + step : ONE - (shift < 24 ? step * 2u : 1u);
                } else {
                    now[element] = ((127 - shift) << 23) | (sign == 0 ? 0 : 0x80000000u);
                }
                GdipCreateMatrix2(now[0], now[1], now[2], now[3], now[4], now[5], &matrix);
                GdipIsMatrixIdentity(matrix, &same);
                GdipIsMatrixEqual(matrix, made[0], &equal);
                say(same ? (equal ? "3" : "1") : (equal ? "2" : "0"));
                GdipDeleteMatrix(matrix);
            }
            end_line();
        }
    }
}

/* 移動だけの行列で、INT への丸めを見る。 */
static void rounding(void) {
    static const REAL FAR[8] = {0x4effffff, 0x4f000000, 0xcf000000, 0xcf000001, 0x50000000, 0x7f800000, 0xff800000, 0x7fc00000};
    int n;
    DWORD i;
    for (n = -24; n <= 24; n++) {
        int point[2] = {0, 1};
        GPOBJ matrix = NULL;
        GdipCreateMatrix2(ONE, 0, 0, ONE, eighths(n), eighths(n), &matrix);
        say("round ");
        say_hex(eighths(n));
        say("=");
        say_status(GdipTransformMatrixPointsI(matrix, point, 1));
        say_words((DWORD *)point, 2);
        end_line();
        GdipDeleteMatrix(matrix);
    }
    for (i = 0; i < 8; i++) {
        int point[2] = {1, 1};
        GPOBJ matrix = NULL;
        GdipCreateMatrix2(ONE, 0, 0, ONE, FAR[i], FAR[i], &matrix);
        say("round ");
        say_hex(FAR[i]);
        say("=");
        say_status(GdipTransformMatrixPointsI(matrix, point, 1));
        say_words((DWORD *)point, 2);
        end_line();
        GdipDeleteMatrix(matrix);
    }
}

static void say_made(DWORD status, GPOBJ matrix) {
    say_status(status);
    if (matrix == NULL || matrix == (GPOBJ)UNSET) {
        say(matrix == NULL ? " null" : " unset");
    } else {
        say_elements(matrix);
        GdipDeleteMatrix(matrix);
    }
    end_line();
}

static void from_rectangle(const char *name, const REAL *rect, const REAL *place) {
    GPOBJ matrix = (GPOBJ)UNSET;
    DWORD status;
    say(name);
    say_words(rect, 4);
    say(" to");
    say_words(place, 6);
    say("=");
    status = GdipCreateMatrix3(rect, place, &matrix);
    say_made(status, matrix);
}

static void from_rectangle_i(const int *rect, const int *place) {
    GPOBJ matrix = (GPOBJ)UNSET;
    DWORD status;
    say("rect_i");
    say_words((const DWORD *)rect, 4);
    say(" to");
    say_words((const DWORD *)place, 6);
    say("=");
    status = GdipCreateMatrix3I(rect, place, &matrix);
    say_made(status, matrix);
}

static void from_rectangles(void) {
    static const REAL RECTS[7][4] = {
        {0, 0, ONE, ONE},
        {0x41200000, 0x41a00000, 0x41f00000, 0x42200000},
        {0xbf000000, 0x3e800000, 0x40490fdb, 0xc02df854},
        {0, 0, 0, ONE},
        {0, 0, ONE, 0},
        {0x3dcccccd, 0x3e4ccccd, 0x33d6bf95, 0x3e99999a},
        {ONE, ONE, 0x7f800000, ONE},
    };
    static const REAL PLACES[5][6] = {
        {0, 0, ONE, 0, 0, ONE},
        {0x41200000, 0x41200000, 0x42480000, 0x41700000, 0x41a00000, 0x42a00000},
        {0x3dcccccd, 0x3e4ccccd, 0x3e99999a, 0x3ecccccd, 0x3f000000, 0x3f19999a},
        {ONE, ONE, ONE, ONE, ONE, ONE},
        {ONE, ONE, 0, ONE, ONE, 0},
    };
    static const int RECTS_I[5][4] = {{0, 0, 1, 1}, {10, 20, 30, 40}, {-7, 3, 9, -11}, {0, 0, 0, 5}, {16777217, 1, 3, 7}};
    static const int PLACES_I[3][6] = {{0, 0, 1, 0, 0, 1}, {10, 10, 50, 15, 20, 80}, {-3, 16777217, 5, 9, 2147483647, 1}};
    DWORD rect;
    DWORD place;
    DWORD i;
    for (rect = 0; rect < 7; rect++) {
        for (place = 0; place < 5; place++) {
            from_rectangle("rect", RECTS[rect], PLACES[place]);
        }
    }
    for (rect = 0; rect < 5; rect++) {
        for (place = 0; place < 3; place++) {
            from_rectangle_i(RECTS_I[rect], PLACES_I[place]);
        }
    }
    for (rect = 0; rect < 80; rect++) {
        REAL from[4];
        REAL to[6];
        /* 後ろの半分は、位置が大きさよりずっと大きい長方形。 */
        for (i = 0; i < 4; i++) {
            from[i] = i < 2 && rect >= 40 ? random_real(134, 150) : random_real(120, 134);
        }
        for (i = 0; i < 6; i++) {
            to[i] = random_real(120, 134);
        }
        from_rectangle("rect", from, to);
    }
    /* 潰れた長方形とされる大きさの境: 幅、高さ、両方、位置のある幅、積が 1 の細い長方形、あふれる長方形。 */
    for (i = 1; i < 40; i++) {
        REAL small = (127 - i) << 23;
        REAL large = (127 + i) << 23;
        REAL from[4] = {0, 0, small, ONE};
        from_rectangle("small", from, PLACES[0]);
        from[2] = ONE;
        from[3] = small;
        from_rectangle("small", from, PLACES[0]);
        from[2] = small;
        from_rectangle("small", from, PLACES[0]);
        from[3] = large;
        from_rectangle("small", from, PLACES[0]);
        from[0] = 0x42c80000;
        from[1] = 0x42c80000;
        from[3] = ONE;
        from_rectangle("small", from, PLACES[0]);
        from[2] = large;
        from[3] = (127 + 3 * i) << 23;
        from_rectangle("small", from, PLACES[0]);
    }
}

static void refusals(void) {
    GPOBJ matrix = NULL;
    GPOBJ none = (GPOBJ)UNSET;
    BOOL answer = 0x5555;
    REAL real[2] = {ONE, ONE};
    int whole[2] = {1, 1};
    static const REAL RECT[4] = {0, 0, ONE, ONE};
    static const int RECT_I[4] = {0, 0, 1, 1};
    static const REAL PLACE[6] = {0, 0, ONE, 0, 0, ONE};
    static const int PLACE_I[6] = {0, 0, 1, 0, 0, 1};
    refused("create.null", GdipCreateMatrix(NULL));
    refused("create2.null", GdipCreateMatrix2(ONE, 0, 0, ONE, 0, 0, NULL));
    refused("create3.null_rect", GdipCreateMatrix3(NULL, PLACE, &none));
    refused("create3.null_points", GdipCreateMatrix3(RECT, NULL, &none));
    refused("create3.null_out", GdipCreateMatrix3(RECT, PLACE, NULL));
    refused("create3i.null_rect", GdipCreateMatrix3I(NULL, PLACE_I, &none));
    refused("create3i.null_points", GdipCreateMatrix3I(RECT_I, NULL, &none));
    refused("create3i.null_out", GdipCreateMatrix3I(RECT_I, PLACE_I, NULL));
    refused("clone.null", GdipCloneMatrix(NULL, &none));
    refused("clone.null_out", GdipCloneMatrix(made[0], NULL));
    refused("untouched", none == (GPOBJ)UNSET);
    refused("delete.null", GdipDeleteMatrix(NULL));
    refused("set.null", GdipSetMatrixElements(NULL, ONE, 0, 0, ONE, 0, 0));
    refused("get.null", GdipGetMatrixElements(NULL, real));
    refused("get.null_out", GdipGetMatrixElements(made[0], NULL));
    refused("multiply.null", GdipMultiplyMatrix(NULL, made[1], 0));
    refused("multiply.null_by", GdipMultiplyMatrix(made[0], NULL, 0));
    refused("translate.null", GdipTranslateMatrix(NULL, ONE, ONE, 0));
    refused("scale.null", GdipScaleMatrix(NULL, ONE, ONE, 0));
    refused("rotate.null", GdipRotateMatrix(NULL, ONE, 0));
    refused("shear.null", GdipShearMatrix(NULL, ONE, ONE, 0));
    refused("invert.null", GdipInvertMatrix(NULL));
    refused("points.null", GdipTransformMatrixPoints(NULL, real, 1));
    refused("points.null_points", GdipTransformMatrixPoints(made[1], NULL, 1));
    refused("points.zero", GdipTransformMatrixPoints(made[1], real, 0));
    refused("points.negative", GdipTransformMatrixPoints(made[1], real, -1));
    refused("points_i.null", GdipTransformMatrixPointsI(NULL, whole, 1));
    refused("points_i.null_zero", GdipTransformMatrixPointsI(made[1], NULL, 0));
    refused("points_i.null_negative", GdipTransformMatrixPointsI(made[1], NULL, -1));
    refused("points_i.none_negative", GdipTransformMatrixPointsI(NULL, whole, -1));
    refused("points_i.zero", GdipTransformMatrixPointsI(made[1], whole, 0));
    refused("points_i.negative", GdipTransformMatrixPointsI(made[1], whole, -1));
    refused("vectors.null", GdipVectorTransformMatrixPoints(NULL, real, 1));
    refused("vectors.null_points", GdipVectorTransformMatrixPoints(made[1], NULL, 1));
    refused("vectors.zero", GdipVectorTransformMatrixPoints(made[1], real, 0));
    refused("vectors.negative", GdipVectorTransformMatrixPoints(made[1], real, -1));
    refused("vectors_i.null", GdipVectorTransformMatrixPointsI(NULL, whole, 1));
    refused("vectors_i.null_points", GdipVectorTransformMatrixPointsI(made[1], NULL, 1));
    refused("vectors_i.zero", GdipVectorTransformMatrixPointsI(made[1], whole, 0));
    refused("vectors_i.negative", GdipVectorTransformMatrixPointsI(made[1], whole, -1));
    refused("invertible.null", GdipIsMatrixInvertible(NULL, &answer));
    refused("invertible.null_out", GdipIsMatrixInvertible(made[0], NULL));
    refused("identity.null", GdipIsMatrixIdentity(NULL, &answer));
    refused("identity.null_out", GdipIsMatrixIdentity(made[0], NULL));
    refused("equal.null", GdipIsMatrixEqual(NULL, made[0], &answer));
    refused("equal.null_other", GdipIsMatrixEqual(made[0], NULL, &answer));
    refused("equal.null_out", GdipIsMatrixEqual(made[0], made[0], NULL));
    refused("answer.untouched", answer == 0x5555);
    {
        GPOBJ nan1 = NULL, nan2 = NULL, nan3 = NULL;
        BOOL same = 0x5555;
        GdipCreateMatrix2(0x7fc00000, 0, 0, ONE, 0, 0, &nan1);
        GdipCreateMatrix2(0x7fc00001, 0, 0, ONE, 0, 0, &nan2);
        GdipCreateMatrix2(0x7fc00000, 0, 0, 0x40000000, 0, 0, &nan3);
        refused("nan.self", GdipIsMatrixEqual(nan1, nan1, &same));
        refused("nan.self.answer", same);
        refused("nan.clone", GdipIsMatrixEqual(nan1, made[21], &same));
        refused("nan.clone.answer", same);
        refused("nan.payload", GdipIsMatrixEqual(nan1, nan2, &same));
        refused("nan.payload.answer", same);
        refused("nan.other", GdipIsMatrixEqual(nan1, nan3, &same));
        refused("nan.other.answer", same);
        refused("nan.one", GdipIsMatrixEqual(nan1, made[0], &same));
        refused("nan.one.answer", same);
        refused("one.nan", GdipIsMatrixEqual(made[0], nan1, &same));
        refused("one.nan.answer", same);
    }
    refused("points.untouched", real[0] == ONE && real[1] == ONE && whole[0] == 1 && whole[1] == 1);
    GdipCloneMatrix(made[4], &matrix);
    refused("multiply.order2", GdipMultiplyMatrix(matrix, made[1], 2));
    refused("multiply.order_negative", GdipMultiplyMatrix(matrix, made[1], -1));
    refused("translate.order2", GdipTranslateMatrix(matrix, ONE, ONE, 2));
    refused("translate.order_negative", GdipTranslateMatrix(matrix, ONE, ONE, -1));
    refused("scale.order2", GdipScaleMatrix(matrix, 0x40000000, 0x40000000, 2));
    refused("rotate.order2", GdipRotateMatrix(matrix, 0x41f00000, 2));
    refused("shear.order2", GdipShearMatrix(matrix, ONE, 0, 2));
    say("after_orders=");
    say_elements(matrix);
    end_line();
    refused("multiply.self", GdipMultiplyMatrix(matrix, matrix, 0));
    refused("multiply.self_order2", GdipMultiplyMatrix(matrix, matrix, 2));
    refused("multiply.null_order2", GdipMultiplyMatrix(matrix, NULL, 2));
    say("squared=");
    say_elements(matrix);
    end_line();
    refused("set", GdipSetMatrixElements(matrix, 0x40000000, 0x40400000, 0x40800000, 0x40a00000, 0x40c00000, 0x40e00000));
    say("after_set=");
    say_elements(matrix);
    end_line();
    refused("delete", GdipDeleteMatrix(matrix));
}

/* GDI+ が起きていないときに作る関数。起動していないことを NULL より先に確かめる。 */
static void stopped(const char *when) {
    GPOBJ got = (GPOBJ)UNSET;
    static const REAL RECT[4] = {0, 0, ONE, ONE};
    static const int RECT_I[4] = {0, 0, 1, 1};
    static const REAL PLACE[6] = {0, 0, ONE, 0, 0, ONE};
    static const int PLACE_I[6] = {0, 0, 1, 0, 0, 1};
    say(when);
    end_line();
    refused("create", GdipCreateMatrix(&got));
    refused("create.null", GdipCreateMatrix(NULL));
    refused("create2", GdipCreateMatrix2(ONE, 0, 0, ONE, 0, 0, &got));
    refused("create3", GdipCreateMatrix3(RECT, PLACE, &got));
    refused("create3i", GdipCreateMatrix3I(RECT_I, PLACE_I, &got));
    refused("got.untouched", got == (GPOBJ)UNSET);
}

/* 行列を受け取る関数は、起きていなくても NULL を InvalidParameter にする。 */
static void stopped_without_matrix(void) {
    GPOBJ got = (GPOBJ)UNSET;
    REAL real[6] = {ONE, ONE, ONE, ONE, ONE, ONE};
    int whole[2] = {1, 1};
    BOOL answer = 0x5555;
    refused("clone", GdipCloneMatrix(NULL, &got));
    refused("got.untouched", got == (GPOBJ)UNSET);
    refused("set", GdipSetMatrixElements(NULL, ONE, 0, 0, ONE, 0, 0));
    refused("get", GdipGetMatrixElements(NULL, real));
    refused("multiply", GdipMultiplyMatrix(NULL, NULL, 0));
    refused("translate", GdipTranslateMatrix(NULL, ONE, ONE, 0));
    refused("scale", GdipScaleMatrix(NULL, ONE, ONE, 0));
    refused("rotate", GdipRotateMatrix(NULL, ONE, 0));
    refused("shear", GdipShearMatrix(NULL, ONE, ONE, 0));
    refused("invert", GdipInvertMatrix(NULL));
    refused("points", GdipTransformMatrixPoints(NULL, real, 1));
    refused("points_i", GdipTransformMatrixPointsI(NULL, whole, 1));
    refused("points_i.negative", GdipTransformMatrixPointsI(NULL, whole, -1));
    refused("vectors", GdipVectorTransformMatrixPoints(NULL, real, 1));
    refused("vectors_i", GdipVectorTransformMatrixPointsI(NULL, whole, 1));
    refused("invertible", GdipIsMatrixInvertible(NULL, &answer));
    refused("identity", GdipIsMatrixIdentity(NULL, &answer));
    refused("equal", GdipIsMatrixEqual(NULL, NULL, &answer));
    refused("answer.untouched", answer == 0x5555);
    say("real.after=");
    say_words(real, 6);
    say_words((const DWORD *)whole, 2);
    end_line();
    refused("delete", GdipDeleteMatrix(NULL));
}

void entry(void) {
    DWORD token;
    DWORD i;
    DWORD j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipmat: start\r\n");
    SetLastError(MARK);
    SetLastError(MARK);
    stopped("before_startup");
    stopped_without_matrix();
    token = gp_start();
    for (i = CHOSEN; i < MATRICES; i++) {
        for (j = 0; j < 6; j++) {
            cells[i][j] = random_real(120, 134);
        }
    }
    for (i = 0; i < MATRICES; i++) {
        GdipCreateMatrix2(cells[i][0], cells[i][1], cells[i][2], cells[i][3], cells[i][4], cells[i][5], &made[i]);
    }
    for (i = 0; i < MATRICES; i++) {
        one(i);
    }
    for (i = 0; i < MATRICES; i++) {
        pairs(i);
        two("translate", GdipTranslateMatrix, i);
        two("scale", GdipScaleMatrix, i);
        two("shear", GdipShearMatrix, i);
        turned(i);
    }
    angles();
    near_identity();
    rounding();
    from_rectangles();
    refusals();
    GdiplusShutdown(token);
    SetLastError(MARK);
    stopped("after_shutdown");
    say("gdipmat: exit\r\n");
    gp_flush();
    ExitProcess(42);
}
