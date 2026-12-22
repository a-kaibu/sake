/*
 * d2d1.dll の、オブジェクトを作らない関数の縦断シナリオ: D2D1SinCos・D2D1Tan・D2D1Vec3Length・
 * D2D1MakeRotateMatrix・D2D1MakeSkewMatrix・D2D1IsMatrixInvertible・D2D1InvertMatrix・D2D1ConvertColorSpace。
 *
 * 引数も結果も float のビットの 16 進で書く (一つのビットの違いも見える)。各関数へ、決めた値 (直角・特異な行列・
 * NaN・無限大・非正規化数など) と、決まった種から作る疑似乱数の値を渡す。疑似乱数の値は、程よい大きさの 1/512 の
 * 倍数と、32 ビットの全ての並びの両方から取る。
 */
#include "out.h"
#include "d2dmath.h"

#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

static char row[256];
static DWORD filled;

static void add(const char *text) {
    while (*text != 0 && filled + 1 < sizeof(row)) {
        row[filled++] = *text++;
    }
}

static void word(DWORD value) {
    int i;
    add(" ");
    for (i = 0; i < 8; i++) {
        DWORD nibble = (value >> (28 - 4 * i)) & 0xFu;
        row[filled++] = (char)(nibble < 10 ? '0' + nibble : 'a' + (nibble - 10));
    }
}

static void words(const DWORD *values, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        word(values[i]);
    }
}

static void end(void) {
    DWORD written = 0;
    add("\r\n");
    WriteFile(out, row, filled, &written, NULL);
    filled = 0;
}

/* 疑似乱数 (xorshift32)。 */
static DWORD seed = 0x2d2d2d2du;

static DWORD next(void) {
    seed ^= seed << 13;
    seed ^= seed >> 17;
    seed ^= seed << 5;
    return seed;
}

/* -limit から limit までの 1/512 の倍数。 */
static DWORD nice(int limit) {
    int range = limit * 1024 + 1;
    int value = (int)(next() % (DWORD)range) - limit * 512;
    return bits_of((float)value / 512.0f);
}

/* 四つに一つは 32 ビットの全ての並びから、他は nice。 */
static DWORD mixed(int limit) {
    DWORD kind = next() & 3u;
    return kind == 0 ? next() : nice(limit);
}

static void sin_cos_tan(DWORD angle) {
    DWORD s = 0xAAAAAAAAu, c = 0xBBBBBBBBu;
    D2D1SinCos(angle, &s, &c);
    add("trig");
    word(angle);
    add(" =");
    word(s);
    word(c);
    word(bits_of(D2D1Tan(angle)));
    end();
}

static void vector(DWORD x, DWORD y, DWORD z) {
    add("vec3");
    word(x);
    word(y);
    word(z);
    add(" =");
    word(bits_of(D2D1Vec3Length(x, y, z)));
    end();
}

static void rotate(DWORD angle, DWORD x, DWORD y) {
    Matrix matrix;
    D2D1MakeRotateMatrix(angle, x, y, &matrix);
    add("rot");
    word(angle);
    word(x);
    word(y);
    add(" =");
    words(matrix.m, 6);
    end();
}

static void skew(DWORD angle_x, DWORD angle_y, DWORD x, DWORD y) {
    Matrix matrix;
    D2D1MakeSkewMatrix(angle_x, angle_y, x, y, &matrix);
    add("skew");
    word(angle_x);
    word(angle_y);
    word(x);
    word(y);
    add(" =");
    words(matrix.m, 6);
    end();
}

static void invert(const Matrix *given) {
    Matrix matrix = *given;
    add("inv");
    words(given->m, 6);
    add(" =");
    word((DWORD)D2D1IsMatrixInvertible(&matrix));
    word((DWORD)D2D1InvertMatrix(&matrix));
    words(matrix.m, 6);
    end();
}

static void convert(DWORD from, DWORD to, DWORD r, DWORD g, DWORD b, DWORD a) {
    Color given, result;
    Color *back;
    given.c[0] = r;
    given.c[1] = g;
    given.c[2] = b;
    given.c[3] = a;
    back = D2D1ConvertColorSpace(&result, from, to, &given);
    add("space");
    word(from);
    word(to);
    words(given.c, 4);
    add(back == &result ? " =" : " !");
    words(result.c, 4);
    end();
}

/* 端の値: 0、-0、1、-1、最小の非正規化数、最小の正規化数、最大の有限の値、無限大、NaN (静かなもの、信号を出すもの、符号つき)。 */
static const DWORD edges[] = {
    0x00000000u, 0x80000000u, 0x3F800000u, 0xBF800000u, 0x00000001u, 0x00800000u, 0x7F7FFFFFu,
    0x7F800000u, 0xFF800000u, 0x7FC00000u, 0xFFC12345u, 0x7F812345u, 0xFFA00001u,
};

/* 度の角: 直角の倍数とその両隣、よく使う角、大きい角。 */
static const float degrees[] = {
    90.0f, 180.0f, 270.0f, 360.0f, -90.0f, -180.0f, -270.0f, -360.0f, 450.0f, 720.0f, -720.0f, 3600.0f, 30.0f, 45.0f, -45.0f,
    60.0f, 120.0f, 135.0f, 1.0f, 0.25f, -0.5f, 1000.0f, 89.99999f, 90.00001f, 359.99997f, -0.00001f, -1e-10f, 1e-10f, 1e10f, -1e10f, 1e30f,
};

/* ラジアンの角。 */
static const float radians[] = {
    0.5f, 1.0f, 1.5707964f, 1.5707963f, 3.1415927f, -1.0f, -1.5707964f, 6.2831855f, 100.0f, 0.001f, -0.25f, 10000.0f, 1e10f, 1e30f, 1e-30f,
};

static const float matrices[][6] = {
    {1, 0, 0, 1, 0, 0}, {2, 0, 0, 4, 1, -8}, {0.5f, 0, 0, 0.25f, 3, 5}, {1, 1, 0, 1, 2, 3}, {2, 1, 1, 1, -1, 4}, {0, 1, -1, 0, 5, 6},
    {1, 2, 2, 4, 0, 0}, {0, 0, 0, 0, 1, 1}, {1, 0, 0, 0, 0, 0}, {3, 6, 1, 2, 7, 7}, {1e-20f, 0, 0, 1e-20f, 0, 0}, {1e20f, 0, 0, 1e20f, 0, 0},
    {1e-19f, 0, 0, 1e-20f, 2, 3}, {1e-19f, 0, 0, 1e-19f, 2, 3}, {-1e20f, 1, 1, 1e20f, 2, 3}, {-1, 0, 0, 1, 0, 0},
};

static const float vectors[][3] = {
    {3, 4, 0}, {1, 2, 2}, {2, 3, 6}, {-1, -2, 2}, {1, 1, 1}, {1e20f, 1e20f, 0}, {1e-30f, 0, 0}, {1e-22f, 1e-22f, 1e-22f}, {1.8e19f, 0, 0},
};

/* 0、弧度に直すと 0 に丸まる非正規化数とその境 (28 と 29)、360 の倍数 (360、720、737280)。 */
static const DWORD vanishing[] = {0, 1, 2, 28, 29, 57, 58, 0x00800000u, 0x43B40000u, 0x44340000u, 0x49340000u};

void entry(void) {
    DWORD i, j, k;
    Matrix matrix;

    out = GetStdHandle(STD_OUTPUT_HANDLE);

    for (i = 0; i < COUNT(edges); i++) {
        sin_cos_tan(edges[i]);
        rotate(edges[i], 0, 0);
        rotate(edges[i], bits_of(3.0f), bits_of(-5.0f));
        rotate(bits_of(30.0f), edges[i], bits_of(2.0f));
        rotate(bits_of(30.0f), bits_of(2.0f), edges[i]);
        skew(edges[i], bits_of(30.0f), bits_of(3.0f), bits_of(-5.0f));
        skew(bits_of(30.0f), edges[i], bits_of(3.0f), bits_of(-5.0f));
        skew(bits_of(30.0f), bits_of(60.0f), edges[i], bits_of(-5.0f));
        skew(bits_of(30.0f), bits_of(60.0f), bits_of(3.0f), edges[i]);
        for (j = 0; j < COUNT(edges); j++) {
            rotate(edges[i], edges[j], edges[(i + j) % COUNT(edges)]);
            skew(edges[i], edges[j], edges[(i + j) % COUNT(edges)], edges[(i + 2 * j) % COUNT(edges)]);
            vector(edges[i], edges[j], 0);
            vector(0, edges[i], edges[j]);
        }
        for (j = 0; j < 6; j++) {
            for (k = 0; k < 6; k++) {
                matrix.m[k] = bits_of(matrices[4][k]);
            }
            matrix.m[j] = edges[i];
            invert(&matrix);
            matrix.m[(j + 1) % 6] = edges[(i + 4) % COUNT(edges)];
            invert(&matrix);
        }
    }

    for (i = 0; i < COUNT(radians); i++) {
        sin_cos_tan(bits_of(radians[i]));
    }
    for (i = 0; i < 400; i++) {
        sin_cos_tan(mixed(16));
    }

    for (i = 0; i < COUNT(degrees); i++) {
        rotate(bits_of(degrees[i]), 0, 0);
        rotate(bits_of(degrees[i]), bits_of(3.0f), bits_of(-5.0f));
        skew(bits_of(degrees[i]), bits_of(degrees[COUNT(degrees) - 1 - i]), bits_of(3.0f), bits_of(-5.0f));
    }
    for (i = 0; i < 400; i++) {
        DWORD angle = mixed(400);
        DWORD x = nice(16);
        rotate(angle, x, nice(16));
    }
    for (i = 0; i < 300; i++) {
        DWORD angle_x = mixed(90);
        DWORD angle_y = mixed(90);
        DWORD x = nice(16);
        skew(angle_x, angle_y, x, nice(16));
    }

    for (i = 0; i < COUNT(matrices); i++) {
        for (k = 0; k < 6; k++) {
            matrix.m[k] = bits_of(matrices[i][k]);
        }
        invert(&matrix);
    }
    for (i = 0; i < 300; i++) {
        for (k = 0; k < 6; k++) {
            matrix.m[k] = i < 200 ? nice(4) : mixed(1000);
        }
        invert(&matrix);
    }

    for (i = 0; i < COUNT(vectors); i++) {
        vector(bits_of(vectors[i][0]), bits_of(vectors[i][1]), bits_of(vectors[i][2]));
    }
    for (i = 0; i < 200; i++) {
        DWORD x = mixed(100);
        DWORD y = mixed(100);
        vector(x, y, mixed(100));
    }

    /* 色空間の番号の全ての組 (列挙の外も)。 */
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 5; j++) {
            DWORD from = i == 4 ? 0xFFFFFFFFu : i;
            DWORD to = j == 4 ? 0xFFFFFFFFu : j;
            convert(from, to, bits_of(0.25f), bits_of(0.5f), bits_of(0.75f), bits_of(0.5f));
            convert(from, to, bits_of(-0.5f), bits_of(1.5f), 0x7F812345u, 0xFFA00001u);
        }
    }
    for (i = 1; i <= 2; i++) {
        for (j = 0; j < COUNT(edges); j++) {
            convert(i, 3 - i, edges[j], edges[(j + 1) % COUNT(edges)], edges[(j + 2) % COUNT(edges)], edges[j]);
        }
        /* 曲線の折れ目 (0.04045 と 0.0031308) の両隣。 */
        for (j = 0; j < 9; j++) {
            DWORD knee = bits_of(i == 1 ? 0.04045f : 0.0031308f);
            convert(i, 3 - i, knee + j - 4, bits_of(1.0f) - j, j + 1, bits_of(0.5f));
        }
        /* 8 ビットの色の全ての段。 */
        for (j = 0; j < 86; j++) {
            convert(i, 3 - i, bits_of((float)(3 * j) / 255.0f), bits_of((float)(3 * j + 1) / 255.0f), bits_of((float)(3 * j + 2) / 255.0f), bits_of(1.0f));
        }
        for (j = 0; j < 200; j++) {
            DWORD r = 0x38000000u + next() % 0x07800000u;
            DWORD g = 0x3C000000u + next() % 0x03800000u;
            DWORD b = 0x3E000000u + next() % 0x01800000u;
            convert(i, 3 - i, r, g, b, bits_of(1.0f));
        }
    }

    /* 入力と結果が同じ番地、sin と cos が同じ番地。 */
    {
        Color color;
        DWORD both = 0;
        for (i = 0; i < 4; i++) {
            color.c[i] = bits_of(0.5f);
        }
        D2D1ConvertColorSpace(&color, 1, 2, &color);
        add("alias");
        words(color.c, 4);
        D2D1SinCos(bits_of(0.5f), &both, &both);
        word(both);
        end();
    }

    /* 最後のエラーは、どの関数の後も前のまま残るか。 */
    {
        DWORD s, c;
        Color color = {{0, 0, 0, 0}};
        Color result;
        SetLastError(0x1234u);
        D2D1SinCos(bits_of(0.5f), &s, &c);
        line("error.sincos", GetLastError());
        D2D1Tan(0x7F800000u);
        line("error.tan", GetLastError());
        D2D1Tan(bits_of(1e30f));
        line("error.tan.large", GetLastError());
        D2D1Vec3Length(0xFF800000u, 0, 0);
        line("error.vec3", GetLastError());
        D2D1MakeRotateMatrix(0x7F800000u, 0, 0, &matrix);
        line("error.rotate", GetLastError());
        D2D1MakeSkewMatrix(0x7F800000u, 0, 0, 0, &matrix);
        line("error.skew", GetLastError());
        for (k = 0; k < 6; k++) {
            matrix.m[k] = 0;
        }
        D2D1IsMatrixInvertible(&matrix);
        line("error.invertible", GetLastError());
        D2D1InvertMatrix(&matrix);
        line("error.invert", GetLastError());
        D2D1ConvertColorSpace(&result, 9, 9, &color);
        line("error.space", GetLastError());
    }

    /* 弧度や一回りの余りが 0 になる角の、傾けの 0 の符号 (原点の周りの傾けだけに表れる)。 */
    for (i = 0; i < COUNT(vanishing); i++) {
        skew(vanishing[i], vanishing[i] | 0x80000000u, 0, 0);
        skew(vanishing[i] | 0x80000000u, vanishing[i], 0x80000000u, 0);
        rotate(vanishing[i] | 0x80000000u, 0, bits_of(1.0f));
    }
    ExitProcess(42);
}
