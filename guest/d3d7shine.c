/*
 * Direct3D 7 のソフトウェアの装置の光: 光の種類・距離による弱まり・材料の鏡面の強さ・頂点の位置と法線・行列・頂点処理の状態を、
 * 乱数で変えながら点を一つずつ描く。前の二つの組では、赤で鏡面、緑で拡散の明るさを読む。
 */
#include "d3d7soft.h"

int _fltused = 0;

#define SIDE 4

typedef HRESULT(WINAPI *GIVE)(void *self, const void *given);
typedef HRESULT(WINAPI *GIVE_AT)(void *self, DWORD index, const void *given);

struct bare {
    float at[3];
    float normal[3];
    DWORD diffuse;
    DWORD specular;
};

static DWORD seed = 0x51f15e7u;

static DWORD number(DWORD below) {
    seed = seed * 0x41c64e6du + 0x3039u;
    return (seed >> 16) % below;
}

/* `low` から `high` まで、16 分の 1 刻みの値。 */
static float pick(LONG low, LONG high) {
    return (float)(low + (LONG)number((DWORD)(high - low + 1))) / 16.0f;
}

static DWORD color(void) {
    DWORD value = number(256);
    value = value << 8 | number(256);
    value = value << 8 | number(256);
    return value << 8 | number(256);
}

static void shown(const struct bare *vertex) {
    HRESULT hr;
    ((CLEAR)SLOT(soft_device, 10))(soft_device, 0, NULL, 1, EMPTY, 1.0f, 0);
    ((CALL1)SLOT(soft_device, 5))(soft_device);
    hr = ((DRAW)SLOT(soft_device, 25))(soft_device, 1, 0xd2, vertex, 1, 0);
    ((CALL1)SLOT(soft_device, 6))(soft_device);
    if (hr != 0) {
        word("draw", (DWORD)hr);
    }
    soft_dump(soft_target, SIDE, 4, EMPTY);
}

static void transform(DWORD which, const float *matrix) {
    ((GIVE_AT)SLOT(soft_device, 11))(soft_device, which, matrix);
}

static void placed(DWORD moved) {
    float matrix[16];
    DWORD i;
    DWORD m;
    for (m = 1; m <= 2; m++) {
        for (i = 0; i < 16; i++) {
            matrix[i] = i % 5 == 0 ? 1.0f : 0.0f;
        }
        for (i = 0; i < 15 && moved != 0; i++) {
            matrix[i] = i % 5 == 0 ? pick(8, 24) : i < 12 && i % 4 != 3 ? pick(-6, 6) : i >= 12 ? pick(-4, 4) : 0.0f;
        }
        if (moved != 0) {
            matrix[2] = matrix[6] = 0.0f;
            matrix[14] = pick(0, 4);
            matrix[10] = 0.5f;
        }
        transform(m, matrix);
    }
}

/* 光の番号 `index` を据える。`plain` なら白。 */
static void lamp(DWORD index, DWORD kind, DWORD plain) {
    float given[26];
    DWORD i;
    for (i = 1; i < 13; i++) {
        given[i] = plain != 0 ? (i < 9 ? 1.0f : 0.0f) : pick(0, 12);
    }
    *(DWORD *)(void *)&given[0] = kind;
    given[13] = pick(-24, 24);
    given[14] = pick(-24, 24);
    given[15] = pick(-48, 8);
    given[16] = pick(-8, 8);
    given[17] = pick(-8, 8);
    given[18] = pick(4, 24);
    given[19] = pick(16, 128);
    given[20] = pick(1, 40);
    given[21] = pick(0, 16);
    given[22] = pick(0, 16);
    given[23] = pick(0, 8);
    given[24] = pick(1, 16);
    given[25] = pick(16, 48);
    if (((GIVE_AT)SLOT(soft_device, 18))(soft_device, index, given) != 0) {
        put(" refused");
    }
    ((SET)SLOT(soft_device, 44))(soft_device, index, 1);
}

static void material(DWORD plain) {
    float given[17];
    DWORD i;
    for (i = 0; i < 16; i++) {
        given[i] = plain != 0 ? 0.0f : pick(0, i < 12 ? 12 : 3);
    }
    if (plain != 0) {
        given[1] = 1.0f;
        given[8] = 1.0f;
    }
    given[16] = pick(4, 192);
    ((GIVE)SLOT(soft_device, 16))(soft_device, given);
}

static void vertex(void) {
    struct bare bare;
    bare.at[0] = pick(-12, 12);
    bare.at[1] = pick(-12, 12);
    bare.at[2] = pick(1, 15);
    bare.normal[0] = pick(-12, 12);
    bare.normal[1] = pick(-12, 12);
    bare.normal[2] = pick(-24, 0);
    bare.diffuse = color();
    bare.specular = color();
    shown(&bare);
}

static void single(DWORD kind, DWORD moved) {
    DWORD k;
    placed(moved);
    lamp(0, kind, 1);
    for (k = 0; k < 4; k++) {
        material(1);
        vertex();
    }
    put("\r\n");
}

/* 頂点処理の状態と色も変える。 */
static void mixed(void) {
    static const DWORD STATES[8][2] = {{141, 2}, {142, 2}, {143, 2}, {145, 3}, {146, 3}, {147, 3}, {148, 3}, {29, 2}};
    DWORD count = 1 + number(3);
    DWORD i;
    placed(number(2));
    for (i = 0; i < 3; i++) {
        DWORD kind = 1 + number(3);
        lamp(i, kind, 0);
        ((SET)SLOT(soft_device, 44))(soft_device, i, i < count);
    }
    put("states");
    for (i = 0; i < 8; i++) {
        DWORD value = number(STATES[i][1]);
        set(STATES[i][0], value);
        put(" ");
        digits(value);
    }
    set(139, color());
    for (i = 0; i < 4; i++) {
        material(0);
        vertex();
    }
    put("\r\n");
}

void entry(void) {
    static const float WIDE[16] = {0.25f, 0, 0, 0, 0, 0.25f, 0, 0, 0, 0, 0.5f, 0, 0, 0, 0, 1.0f};
    static const char *const KINDS[3] = {"point", "spot", "along"};
    DWORD kind;
    DWORD moved;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7shine: start\r\n");
    soft_begin();
    soft_open(SIDE, 0);
    transform(3, WIDE);
    set(29, 1);
    set(145, 0);
    set(146, 0);
    for (moved = 0; moved < 2; moved++) {
        for (kind = 1; kind <= 3; kind++) {
            put(KINDS[kind - 1]);
            put(moved != 0 ? " moved\r\n" : "\r\n");
            for (i = 0; i < 30; i++) {
                single(kind, moved);
            }
        }
    }
    put("mixed\r\n");
    for (i = 0; i < 160; i++) {
        mixed();
    }
    soft_close();
    soft_end();
    put("d3d7shine: exit\r\n");
    ExitProcess(42);
}
