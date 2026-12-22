/*
 * D3DX 9 (d3dx9_35.dll) の計算の関数のうち、逆数と平方根の逆数の近似の命令 (RCPSS・RSQRTSS) を使うものの測定。
 *
 * 近似の値は CPU の製造元ごとに違うので、答えの語は書けない。代わりに、測って決めた計算の規則 (docs/measured/d3dx9.md) を
 * ここでも同じ CPU の命令で一つずつ計算し、答えの全ての語・戻り値・例外の旗が一致した回の数を書く。違えば、その回の
 * 語を並べて書く。計算の相手の順は命令の一つ目のオペランドを左に書く (二つとも NaN なら左が残る)。
 */
#include "dxmath.h"

#define ROUNDS 20
#define ONE 0x3F800000u
#define TWO 0x40000000u
#define THREE 0x40400000u
#define HALF 0x3F000000u
#define SIGN 0x80000000u
/* 2^-46。 */
#define SHORTEST 0x28800000u

static const FUNCTION functions[] = {
    {"D3DXMatrixInverse", "ODM", 16},
    {"D3DXMatrixInverse", "OnM", 16},
    {"D3DXMatrixRotationAxis", "O3f", 16},
    {"D3DXMatrixLookAtLH", "O3!33", 16},
    {"D3DXMatrixLookAtRH", "O3!33", 16},
    {"D3DXPlaneFromPoints", "O333", 4},
    {"D3DXPlaneNormalize", "O4", 4},
    {"D3DXPlaneIntersectLine", "O433", 3},
    {"D3DXQuaternionRotationAxis", "O3f", 4},
    {"D3DXQuaternionNormalize", "O4", 4},
    {"D3DXQuaternionInverse", "O4", 4},
    {"D3DXVec2Normalize", "O2", 2},
    {"D3DXVec2TransformCoord", "O2M", 2},
    {"D3DXVec2TransformCoordArray", "OS2SM!T", 2},
    {"D3DXVec3Normalize", "O3", 3},
    {"D3DXVec3TransformCoord", "O3M", 3},
    {"D3DXVec3TransformCoordArray", "OS3SM!T", 3},
    {"D3DXVec3Project", "O3VMMM", 3},
    {"D3DXVec3Project", "O3VMnn", 3},
    {"D3DXVec3Project", "O3nMnM", 3},
    {"D3DXVec3Project", "O3nnnn", 3},
    {"D3DXVec3Project", "O3VnMM", 3},
    {"D3DXVec3Unproject", "O3nnnn", 3},
    {"D3DXVec3Unproject", "O3VMMn", 3},
    {"D3DXVec3Unproject", "O3VMMM", 3},
    {"D3DXVec3Unproject", "O3nMnM", 3},
    {"D3DXVec4Normalize", "O4", 4},
};

/* 呼ぶ前に xmm の登録に残しておく値: 0・非正規化数・SNaN・無限大。 */
static const DWORD leftovers[] = {0x00000000u, 0x00000001u, 0x7F800001u, 0x7F800000u};

/* ---- SSE の単精度 (float のビット)。 */

#define SSE_OPERATION(name, instruction) \
    static DWORD name(DWORD left, DWORD right) { \
        DWORD result = 0; \
        __asm__ volatile("movss %1, %%xmm0\n " instruction " %2, %%xmm0\n movss %%xmm0, %0" : "=m"(result) : "m"(left), "m"(right)); \
        return result; \
    }
SSE_OPERATION(add, "addss")
SSE_OPERATION(sub, "subss")
SSE_OPERATION(mul, "mulss")

static DWORD near_reciprocal(DWORD value) {
    DWORD result = 0;
    __asm__ volatile("rcpss %1, %%xmm0\n movss %%xmm0, %0" : "=m"(result) : "m"(value));
    return result;
}

static DWORD near_root(DWORD value) {
    DWORD result = 0;
    __asm__ volatile("rsqrtss %1, %%xmm0\n movss %%xmm0, %0" : "=m"(result) : "m"(value));
    return result;
}

#define LESS 1
#define EQUAL 0
#define GREATER 2
#define UNORDERED 3

static int order(DWORD left, DWORD right) {
    DWORD state = 0;
    __asm__ volatile("movss %1, %%xmm0\n comiss %2, %%xmm0\n pushfl\n popl %0" : "=r"(state) : "m"(left), "m"(right) : "cc");
    return state & 4u ? UNORDERED : state & 1u ? LESS : state & 0x40u ? EQUAL : GREATER;
}

/* ---- x87 の登録の値。 */

typedef struct {
    DWORD word[3];
} WIDE;

static WIDE wide(DWORD value) {
    WIDE result = {{0, 0, 0}};
    __asm__ volatile("flds %1\n fstpt %0" : "=m"(result) : "m"(value));
    return result;
}

static WIDE whole(DWORD value) {
    WIDE result = {{0, 0, 0}};
    DWORD pair[2];
    pair[0] = value;
    pair[1] = 0;
    __asm__ volatile("fildll %1\n fstpt %0" : "=m"(result) : "m"(pair));
    return result;
}

static DWORD single(WIDE value) {
    DWORD result = 0;
    __asm__ volatile("fldt %1\n fstps %0" : "=m"(result) : "m"(value));
    return result;
}

static WIDE stored(WIDE value) {
    return wide(single(value));
}

static WIDE negated(WIDE value) {
    value.word[2] ^= 0x8000u;
    return value;
}

/* 相手が登録に在る演算 (符号の順が書き方で揺れるので、FADDP・FMULP・FSUBP・FDIVP をバイトで書く)。 */
#define REGISTER_OPERATION(name, code) \
    static WIDE name(WIDE left, WIDE right) { \
        WIDE result = {{0, 0, 0}}; \
        __asm__ volatile("fldt %1\n fldt %2\n .byte 0xDE, " code "\n fstpt %0" : "=m"(result) : "m"(left), "m"(right)); \
        return result; \
    }
REGISTER_OPERATION(wide_add, "0xC1")
REGISTER_OPERATION(wide_sub, "0xE9")
REGISTER_OPERATION(wide_mul, "0xC9")
REGISTER_OPERATION(wide_div, "0xF9")

/* 相手をメモリの float から直に読む演算。 */
#define MEMORY_OPERATION(name, instruction) \
    static WIDE name(WIDE left, DWORD right) { \
        WIDE result = {{0, 0, 0}}; \
        __asm__ volatile("fldt %1\n " instruction " %2\n fstpt %0" : "=m"(result) : "m"(left), "m"(right)); \
        return result; \
    }
MEMORY_OPERATION(add_memory, "fadds")
MEMORY_OPERATION(sub_memory, "fsubs")
MEMORY_OPERATION(mul_memory, "fmuls")

static void sin_cos(WIDE angle, WIDE *sin, WIDE *cos) {
    __asm__ volatile("fldt %2\n fsincos\n fstpt %1\n fstpt %0" : "=m"(*sin), "=m"(*cos) : "m"(angle));
}

/* ---- 規則。 */

/* 長さの二乗から長さの逆数。 */
static DWORD over_root(DWORD square) {
    DWORD near = near_root(square);
    return mul(mul(HALF, near), sub(THREE, mul(mul(square, near), near)));
}

/* 逆数の近似を一回直したもの。 */
static DWORD over(DWORD value) {
    DWORD near = near_reciprocal(value);
    return sub(add(near, near), mul(mul(near, value), near));
}

/* 前の三つの長さで words 語を割る。短すぎるか NaN なら 0。 */
static void over_length(DWORD *to, const DWORD *from, DWORD words) {
    DWORD square = add(add(mul(from[0], from[0]), mul(from[1], from[1])), mul(from[2], from[2]));
    int long_enough = order(square, SHORTEST) == EQUAL || order(square, SHORTEST) == GREATER;
    DWORD scale = long_enough ? over_root(square) : 0;
    DWORD i;
    for (i = 0; i < words; i++) {
        to[i] = long_enough ? mul(scale, from[i]) : 0;
    }
}

static void copy(DWORD *to, const DWORD *from, DWORD words) {
    DWORD i;
    for (i = 0; i < words; i++) {
        to[i] = from[i];
    }
}

/* 行列の積。0 行と 3 行は二つずつ、1 行と 2 行は順に足す。 */
static void multiply(DWORD *to, const DWORD *left, const DWORD *right) {
    DWORD row, column, i;
    for (row = 0; row < 4; row++) {
        for (column = 0; column < 4; column++) {
            DWORD t[4];
            for (i = 0; i < 4; i++) {
                DWORD x = left[row * 4 + i], y = right[i * 4 + column];
                t[i] = row == 3 ? mul(y, x) : mul(x, y);
            }
            to[row * 4 + column] = row == 0 || row == 3 ? add(add(t[0], t[1]), add(t[2], t[3])) : add(add(add(t[0], t[1]), t[2]), t[3]);
        }
    }
}

static void each(DWORD *to, DWORD (*operation)(DWORD, DWORD), const DWORD *left, const DWORD *right) {
    DWORD t[4], i;
    for (i = 0; i < 4; i++) {
        t[i] = operation(left[i], right[i]);
    }
    copy(to, t, 4);
}

/* 四つの値を order の順 (四つの番号) に並べ替える。 */
static void shuffled(DWORD *to, const DWORD *from, DWORD order_of) {
    DWORD t[4], i;
    for (i = 0; i < 4; i++) {
        t[i] = from[order_of >> (12 - 4 * i) & 3u];
    }
    copy(to, t, 4);
}
#define HALVES 0x2301u
#define NEIGHBOURS 0x1032u

/* 二つの行の積と、それを former と latter に掛けた四つの組。 */
static void spread(DWORD t[4][4], const DWORD *x, const DWORD *y, const DWORD *former, const DWORD *latter) {
    DWORD p[4];
    each(p, mul, x, y);
    shuffled(p, p, NEIGHBOURS);
    each(t[0], mul, former, p);
    each(t[1], mul, latter, p);
    shuffled(p, p, HALVES);
    each(t[2], mul, former, p);
    each(t[3], mul, latter, p);
}

/* 逆行列。行列式が 0 か NaN なら 0 を返し、to には触れない。 */
static int inverse(DWORD *to, DWORD *determinant_of, const DWORD *matrix) {
    DWORD r[4][4], m[4][4], t[4][4], q[4], i, k, value, near, scale;
    int found;
    for (i = 0; i < 16; i++) {
        r[i % 4][i / 4] = matrix[i];
    }
    shuffled(r[1], r[1], HALVES);
    shuffled(r[3], r[3], HALVES);

    spread(t, r[2], r[3], r[1], r[0]);
    each(m[0], sub, t[2], t[0]);
    each(m[1], sub, t[3], t[1]);
    shuffled(m[1], m[1], HALVES);

    spread(t, r[1], r[2], r[3], r[0]);
    each(m[0], add, t[0], m[0]);
    each(m[0], sub, m[0], t[2]);
    each(m[3], sub, t[3], t[1]);
    shuffled(m[3], m[3], HALVES);

    shuffled(q, r[1], HALVES);
    shuffled(r[2], r[2], HALVES);
    spread(t, q, r[3], r[2], r[0]);
    each(m[0], add, t[0], m[0]);
    each(m[0], sub, m[0], t[2]);
    each(m[2], sub, t[3], t[1]);
    shuffled(m[2], m[2], HALVES);

    spread(t, r[0], r[1], r[3], r[2]);
    each(m[2], add, t[0], m[2]);
    each(m[2], sub, t[2], m[2]);
    each(m[3], sub, t[1], m[3]);
    each(m[3], sub, m[3], t[3]);

    spread(t, r[0], r[3], r[2], r[1]);
    each(m[1], sub, m[1], t[0]);
    each(m[1], add, t[2], m[1]);
    each(m[2], add, t[1], m[2]);
    each(m[2], sub, m[2], t[3]);

    spread(t, r[0], r[2], r[3], r[1]);
    each(m[1], add, t[0], m[1]);
    each(m[1], sub, m[1], t[2]);
    each(m[3], sub, m[3], t[1]);
    each(m[3], add, t[3], m[3]);

    each(q, mul, r[0], m[0]);
    shuffled(t[0], q, HALVES);
    each(q, add, t[0], q);
    value = add(q[1], q[0]);
    found = order(value, 0) == LESS || order(value, 0) == GREATER;
    if (!found) {
        return 0;
    }
    *determinant_of = value;
    near = near_reciprocal(value);
    scale = sub(add(near, near), mul(mul(near, near), value));
    for (i = 0; i < 4; i++) {
        for (k = 0; k < 4; k++) {
            to[i * 4 + k] = mul(m[i][k], scale);
        }
    }
    return 1;
}

typedef enum { ALIGNED, UNALIGNED, BULK } ROUTE;

/* 点 (w は 1) と、行列の列 column の積の和。 */
static DWORD along(const DWORD *point, DWORD size, const DWORD *matrix, DWORD column, ROUTE route) {
    DWORD x = point[0], y = point[1], a0 = matrix[column], b = matrix[4 + column], c = matrix[8 + column], d = matrix[12 + column];
    if (size == 2) {
        return route == BULK ? add(add(mul(a0, x), mul(b, y)), d) : add(add(mul(x, a0), d), mul(y, b));
    }
    switch (route) {
    case ALIGNED:
        return add(add(mul(y, b), mul(x, a0)), add(mul(point[2], c), d));
    case UNALIGNED:
        return add(add(mul(b, y), mul(a0, x)), add(mul(c, point[2]), d));
    default:
        return add(add(add(mul(a0, x), mul(b, y)), mul(c, point[2])), d);
    }
}

/* 点を変換して w で割った座標。 */
static void coordinate(DWORD *to, const DWORD *point, DWORD size, const DWORD *matrix, ROUTE route) {
    DWORD moved[4], i, scale = 0;
    for (i = 0; i < 4; i++) {
        moved[i] = route != BULK || i < size || i == 3 ? along(point, size, matrix, i, route) : 0;
    }
    if (route == BULK) {
        scale = over(moved[3]);
    } else if (size == 2) {
        DWORD near = near_reciprocal(moved[3]);
        scale = sub(add(near, near), mul(mul(near, near), moved[3]));
    } else {
        for (i = 0; i < 4; i++) {
            scale = over(moved[i]);
        }
    }
    for (i = 0; i < 4; i++) {
        if (route != BULK || i < size) {
            DWORD value = size == 3 && route != BULK ? mul(scale, moved[i]) : mul(moved[i], scale);
            if (i < size) {
                to[i] = value;
            }
        }
    }
}

static void cross(DWORD *to, const DWORD *p, const DWORD *q) {
    to[0] = single(wide_sub(mul_memory(wide(q[2]), p[1]), mul_memory(wide(p[2]), q[1])));
    to[1] = single(wide_sub(mul_memory(wide(p[2]), q[0]), mul_memory(wide(p[0]), q[2])));
    to[2] = single(wide_sub(mul_memory(wide(p[0]), q[1]), mul_memory(wide(q[0]), p[1])));
}

static void look_at(DWORD *to, const DWORD *eye, const DWORD *at, const DWORD *up, int right_handed) {
    DWORD axis[3][3], forward[3], i, k;
    for (i = 0; i < 3; i++) {
        forward[i] = right_handed ? single(sub_memory(wide(eye[i]), at[i])) : single(sub_memory(wide(at[i]), eye[i]));
    }
    over_length(axis[2], forward, 3);
    cross(forward, up, axis[2]);
    over_length(axis[0], forward, 3);
    cross(axis[1], axis[2], axis[0]);
    for (k = 0; k < 3; k++) {
        const DWORD *p = axis[k];
        WIDE sum = wide_add(wide_mul(wide(p[0]), wide(eye[0])), wide_mul(wide(p[1]), wide(eye[1])));
        for (i = 0; i < 3; i++) {
            to[i * 4 + k] = p[i];
        }
        to[12 + k] = single(negated(wide_add(sum, wide_mul(wide(p[2]), wide(eye[2])))));
        to[k * 4 + 3] = 0;
    }
    to[15] = ONE;
}

static void rotation_axis(DWORD *to, const DWORD *axis, DWORD angle_of) {
    static const DWORD pairs[3][3] = {{0, 1, 2}, {2, 0, 1}, {1, 2, 0}};
    WIDE sin, cos, rest, v[3];
    DWORD unit[3], i;
    sin_cos(wide(angle_of), &sin, &cos);
    cos = stored(cos);
    sin = stored(sin);
    rest = stored(wide_sub(wide(ONE), cos));
    over_length(unit, axis, 3);
    for (i = 0; i < 3; i++) {
        v[i] = wide(unit[i]);
    }
    for (i = 0; i < 16; i++) {
        to[i] = i == 15 ? ONE : 0;
    }
    for (i = 0; i < 3; i++) {
        DWORD x = pairs[i][0], y = pairs[i][1], z = pairs[i][2];
        WIDE product = stored(wide_mul(wide_mul(v[x < y ? x : y], v[x < y ? y : x]), rest));
        WIDE turned = wide_mul(v[z], sin);
        to[i * 4 + i] = single(wide_add(wide_mul(wide_mul(v[i], v[i]), rest), cos));
        to[x * 4 + y] = single(wide_add(product, turned));
        to[y * 4 + x] = single(wide_sub(product, turned));
    }
}

/* 画面 V の、射影した座標と画面の座標の間の変換。 */
static void screen(DWORD *point, const DWORD *view, int back) {
    WIDE x = wide(point[0]), y = wide(point[1]), z = wide(point[2]);
    WIDE one = wide(ONE), high = wide(view[5]);
    if (back) {
        WIDE two = wide(TWO);
        point[0] = single(wide_sub(wide_div(wide_mul(wide_sub(x, whole(view[0])), two), whole(view[2])), one));
        point[1] = single(wide_add(negated(wide_div(wide_mul(wide_sub(y, whole(view[1])), two), whole(view[3]))), one));
        point[2] = single(wide_div(sub_memory(z, view[4]), sub_memory(high, view[4])));
    } else {
        WIDE half = wide(HALF);
        point[0] = single(wide_add(wide_mul(wide_mul(wide_add(one, x), whole(view[2])), half), whole(view[0])));
        point[1] = single(wide_add(wide_mul(wide_mul(wide_sub(one, y), whole(view[3])), half), whole(view[1])));
        point[2] = single(add_memory(wide_mul(z, sub_memory(high, view[4])), view[4]));
    }
}

/* pool を指す引数の、呼ぶ前の入力。 */
static const DWORD *input(DWORD argument) {
    return asked + (argument - (DWORD)pool) / 4;
}

static ROUTE route_of(DWORD address) {
    return address % 16u == 0 ? ALIGNED : UNALIGNED;
}

/* 射影 (back なら逆)。引数は 答え・点・画面・射影・視点・世界。 */
static void through(DWORD *to, int back) {
    static const DWORD identity[16] = {ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE};
    DWORD product[16], reversed[16], point[3], ignored, i, joined = 0;
    ROUTE route = ALIGNED;
    copy(product, identity, 16);
    for (i = 5; i > 2; i--) {
        if (a[i] == 0) {
            continue;
        }
        if (joined++ == 0) {
            copy(product, input(a[i]), 16);
            route = route_of(a[i]);
        } else {
            DWORD left[16];
            copy(left, product, 16);
            multiply(product, left, input(a[i]));
            route = ALIGNED;
        }
    }
    copy(point, input(a[1]), 3);
    if (back) {
        if (joined != 0 && inverse(reversed, &ignored, product)) {
            copy(product, reversed, 16);
        }
        if (a[2] != 0) {
            screen(point, input(a[2]), 1);
        }
        coordinate(to, point, 3, product, ALIGNED);
        return;
    }
    coordinate(to, point, 3, product, route);
    if (a[2] != 0) {
        screen(to, input(a[2]), 0);
    }
}

static int is(const char *name, const char *other) {
    while (*name != 0 && *name == *other) {
        name++;
        other++;
    }
    return *name == *other;
}

/* 規則の答えを to に、行列式を determinant_of に書き、戻り値 (答えの番地なら 1) を返す。 */
static DWORD rule(const char *name, DWORD *to, DWORD *determinant_of) {
    const DWORD *first = input(a[1]);
    DWORD i;
    if (is(name, "D3DXMatrixInverse")) {
        DWORD value = 0;
        if (!inverse(to, &value, input(a[2]))) {
            return 0;
        }
        *determinant_of = a[1] != 0 ? value : UNTOUCHED;
    } else if (is(name, "D3DXMatrixRotationAxis")) {
        rotation_axis(to, first, a[2]);
    } else if (is(name, "D3DXMatrixLookAtLH") || is(name, "D3DXMatrixLookAtRH")) {
        look_at(to, first, input(a[2]), input(a[3]), name[16] == 'R');
    } else if (is(name, "D3DXPlaneFromPoints")) {
        const DWORD *q = input(a[2]), *r = input(a[3]);
        DWORD u[3], v[3], n[3], scale;
        for (i = 0; i < 3; i++) {
            u[i] = sub(first[i], q[i]);
            v[i] = sub(first[i], r[i]);
        }
        n[0] = sub(mul(v[2], u[1]), mul(u[2], v[1]));
        n[1] = sub(mul(v[0], u[2]), mul(u[0], v[2]));
        n[2] = sub(mul(v[1], u[0]), mul(u[1], v[0]));
        scale = over_root(add(add(mul(n[0], n[0]), mul(n[2], n[2])), mul(n[1], n[1])));
        for (i = 0; i < 3; i++) {
            n[i] = mul(n[i], scale);
        }
        to[3] = add(mul(first[0], n[0]), add(mul(first[1], n[1]), mul(n[2], first[2]))) ^ SIGN;
        copy(to, n, 3);
    } else if (is(name, "D3DXPlaneNormalize")) {
        over_length(to, first, 4);
    } else if (is(name, "D3DXPlaneIntersectLine")) {
        const DWORD *from = input(a[2]), *end = input(a[3]);
        DWORD start = add(add(mul(first[0], from[0]), mul(first[2], from[2])), add(mul(first[1], from[1]), 0));
        DWORD last = add(add(mul(first[0], end[0]), mul(first[2], end[2])), add(mul(first[1], end[1]), 0));
        DWORD slope = sub(start, last) ^ SIGN;
        /* 平行でも、面までの距離の計算の旗が残る。 */
        DWORD distance = add(start, first[3]);
        DWORD at;
        /* 点を読んだ登録の上の二つの欄は残った値のままで、その計算の旗も残る。 */
        add(leftover, 0);
        int crossing = order(slope, 0);
        if (crossing == EQUAL || crossing == UNORDERED) {
            return 0;
        }
        at = mul(distance, over(slope));
        /* 四つ目の欄は 0 で、無限大を掛けた旗だけが残る。 */
        mul(at, 0);
        for (i = 0; i < 3; i++) {
            to[i] = sub(from[i], mul(sub(end[i], from[i]), at));
        }
    } else if (is(name, "D3DXQuaternionRotationAxis")) {
        WIDE sin, cos;
        DWORD unit[3];
        sin_cos(wide_mul(wide(a[2]), wide(HALF)), &sin, &cos);
        to[3] = single(cos);
        i = single(sin);
        over_length(unit, first, 3);
        to[0] = single(wide_mul(wide(unit[0]), wide(i)));
        to[1] = single(wide_mul(wide(unit[1]), wide(i)));
        to[2] = single(wide_mul(wide(unit[2]), wide(i)));
    } else if (is(name, "D3DXQuaternionNormalize") || is(name, "D3DXVec4Normalize")) {
        DWORD square = add(add(mul(first[0], first[0]), mul(first[1], first[1])), add(mul(first[2], first[2]), mul(first[3], first[3])));
        DWORD near = near_root(square);
        DWORD scale = mul(mul(HALF, near), sub(THREE, mul(square, mul(near, near))));
        for (i = 0; i < 4; i++) {
            to[i] = mul(first[i], scale);
        }
    } else if (is(name, "D3DXQuaternionInverse")) {
        DWORD square = add(add(mul(first[2], first[2]), mul(first[0], first[0])), add(mul(first[3], first[3]), mul(first[1], first[1])));
        DWORD scale = over(square);
        for (i = 0; i < 4; i++) {
            to[i] = mul(scale, i < 3 ? first[i] ^ SIGN : first[i]);
        }
    } else if (is(name, "D3DXVec2Normalize")) {
        DWORD square = add(mul(first[0], first[0]), mul(first[1], first[1]));
        DWORD scale = 0;
        int too_short = order(square, SHORTEST) == LESS;
        if (!too_short) {
            scale = over_root(square);
        }
        to[0] = too_short ? 0 : mul(first[0], scale);
        to[1] = too_short ? 0 : mul(scale, first[1]);
    } else if (is(name, "D3DXVec3Normalize")) {
        over_length(to, first, 3);
    } else if (is(name, "D3DXVec2TransformCoord") || is(name, "D3DXVec3TransformCoord")) {
        coordinate(to, first, (DWORD)(name[7] - '0'), input(a[2]), route_of(a[2]));
    } else if (is(name, "D3DXVec2TransformCoordArray") || is(name, "D3DXVec3TransformCoordArray")) {
        DWORD bulk = a[5] < 11 ? 0 : a[5] / 4 * 4;
        for (i = 0; i < a[5]; i++) {
            coordinate(to + i * a[1] / 4, input(a[2]) + i * a[3] / 4, (DWORD)(name[7] - '0'), input(a[4]), i < bulk ? BULK : route_of(a[4]));
        }
    } else {
        through(to, is(name, "D3DXVec3Unproject"));
    }
    return 1;
}

__declspec(noreturn) void entry(void) {
    HANDLE module;
    DWORD f;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    module = LoadLibraryA("d3dx9_35.dll");
    for (f = 0; f < sizeof(functions) / sizeof(functions[0]); f++) {
        const FUNCTION *about = &functions[f];
        void *function = GetProcAddress(module, about->name);
        DWORD matched = 0;
        DWORD answered = 0;
        DWORD error = 0;
        DWORD round;
        for (round = 0; round < ROUNDS * 2; round++) {
            static DWORD wants[ELEMENTS * ELEMENT_WORDS + 1];
            DWORD wide_mode = round % 2;
            DWORD wants_return, wants_flags, wants_determinant = UNTOUCHED, i;
            int equal;
            leftover = leftovers[round / 2 % 4u];
            seed = seed_of(f, round / 2);
            prepare(about, round / 2);
            SetLastError(1234);
            ask(function, wide_mode);
            error |= GetLastError() ^ 1234u;
            for (i = 0; i <= wanted; i++) {
                wants[i] = guarded || i >= wanted ? UNTOUCHED : asked[i + (a[0] - (DWORD)pool) / 4];
            }
            clear();
            precision(wide_mode);
            wants_return = rule(about->name, wants, &wants_determinant);
            wants_flags = raised();
            precision(0);
            equal = returned[wide_mode][0] == wants_return && flags[wide_mode] == wants_flags && determinant[wide_mode] == wants_determinant;
            for (i = 0; i <= wanted; i++) {
                equal = equal && answer[wide_mode][i] == wants[i];
            }
            matched += equal ? 1u : 0u;
            answered += wants_return;
            if (!equal) {
                say("  round");
                say_word(round);
                say(" answer");
                say_word(returned[wide_mode][0]);
                say_word(flags[wide_mode]);
                say_word(determinant[wide_mode]);
                for (i = 0; i <= wanted; i++) {
                    say_word(answer[wide_mode][i]);
                }
                say(" rule");
                say_word(wants_return);
                say_word(wants_flags);
                say_word(wants_determinant);
                for (i = 0; i <= wanted; i++) {
                    say_word(wants[i]);
                }
                say("\r\n");
            }
            if (used > sizeof(text) / 2) {
                flush();
            }
        }
        say(about->name);
        say(" ");
        say(about->takes);
        say(" rounds");
        say_word(ROUNDS * 2);
        say(" matched");
        say_word(matched);
        say(" answered");
        say_word(answered);
        say(" error");
        say_word(error);
        say("\r\n");
    }
    flush();
    ExitProcess(42);
}
