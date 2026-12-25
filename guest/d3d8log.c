/*
 * Direct3D 8 の段の位置を読むゲスト (d3d8)。異方性と線形の三角形の一つの画素が、縮める画素から拡げる画素へ移る D3DTSS_MIPMAPLODBIAS の語を
 * 二分探索して書く。
 */
#include "d3d8scene.h"

static void *plain;

static void make_plain(void) {
    DWORD k, y, x;
    line("plain", SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 64, 64, 0, 0, 21, 1, (DWORD)&plain));
    for (k = 0; k < 7; k++) {
        DWORD locked[2] = {0, 0};
        DWORD side = 64u >> k;
        SLOT(CALL4, plain, TEXTURE8_LOCK_RECT)(plain, k, (DWORD)locked, 0, 0);
        for (y = 0; y < side; y++) {
            for (x = 0; x < side; x++) {
                ((DWORD *)(locked[1] + y * locked[0]))[x] = word() | 0xFF000000u;
            }
        }
        SLOT(CALL1, plain, TEXTURE8_UNLOCK_RECT)(plain, k);
    }
}

typedef struct {
    float x, y, z, w;
    DWORD color;
    float u, v;
} CORNER;

static CORNER corners[3];
static DWORD column, row;

static DWORD shade(DWORD bias) {
    DWORD locked[2] = {0, 0};
    DWORD answer;
    stage(0, 19, bias);
    call0(DEVICE8_BEGIN_SCENE);
    draw_up(4, 1, (const DWORD *)corners, 7);
    call0(DEVICE8_END_SCENE);
    SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10);
    answer = ((const DWORD *)(locked[1] + row * locked[0]))[column];
    SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
    return answer;
}

/* 三角形 `corners` の画素 (`column`, `row`) が、縮める画素になる一番小さいずらし。 */
static void edge(DWORD kind) {
    DWORD low;
    DWORD high;
    DWORD words[24];
    DWORD count = 0;
    DWORD i;
    /* 符号と大きさの語を、-8 から 8 の並んだ番号へ写す: 0 から 0x7FFFFFFF の下半分が負。 */
    DWORD usual = shade(bits(-12.0f));
    DWORD other = shade(bits(3.0f));
    low = 0x40FFFFFFu - bits(8.0f);
    high = 0x41000000u + bits(8.0f);
    if (usual == other) {
        return;
    }
    while (high - low > 1) {
        DWORD middle = low + (high - low) / 2;
        DWORD bias = middle >= 0x41000000u ? middle - 0x41000000u : 0x80000000u | (0x40FFFFFFu - middle);
        if (shade(bias) != usual) {
            high = middle;
        } else {
            low = middle;
        }
    }
    words[count++] = column;
    words[count++] = row;
    words[count++] = high >= 0x41000000u ? high - 0x41000000u : 0x80000000u | (0x40FFFFFFu - high);
    for (i = 0; i < 3; i++) {
        words[count++] = bits(corners[i].x);
        words[count++] = bits(corners[i].y);
        words[count++] = bits(corners[i].w);
        words[count++] = bits(corners[i].u);
        words[count++] = bits(corners[i].v);
    }
    d3d_words("log", kind, words, count);
}

static void corner(DWORD i, float x, float y, float w, float u, float v) {
    corners[i].x = x;
    corners[i].y = y;
    corners[i].z = 0;
    corners[i].w = w;
    corners[i].color = 0xFFFFFFFFu;
    corners[i].u = u;
    corners[i].v = v;
}

/* 向きの傾き `slopes` に `scale` を掛けた、遠近の無い三角形。 */
static void flat(const float *slopes, float scale) {
    float a = slopes[0] * scale / 64.0f;
    float b = slopes[1] * scale / 64.0f;
    float c = slopes[2] * scale / 64.0f;
    float d = slopes[3] * scale / 64.0f;
    corner(0, 0, 0, 1, 0, 0);
    corner(1, 4, 0, 1, a * 4, b * 4);
    corner(2, 0, 4, 1, c * 4, d * 4);
}

void entry(void) {
    static const float slopes[][4] = {{1, 0, 0, 2}, {1, 0, 0, 1.25f}, {1, 0.5f, -0.5f, 1.5f}, {0.25f, 1, 1.125f, 0.25f}, {1, 0, 0, 16}, {1, 0, 0, 24}, {1.5f, 0, 0, 1}};
    DWORD i, kind;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8log");
    make_plain();
    usual_states();
    render(22, 1);
    render(7, 0);
    stage(0, 1, 2);
    stage(0, 2, 2);
    stage(0, 4, 2);
    stage(0, 5, 2);
    stage(0, 11, 0);
    stage(0, 24, 0);
    stage(0, 13, 1);
    stage(0, 14, 1);
    stage(0, 16, 1);
    stage(0, 17, 2);
    stage(0, 18, 1);
    stage(0, 20, 0);
    stage(0, 21, 16);
    stage(1, 1, 1);
    stage(1, 4, 1);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)plain);
    call1(DEVICE8_SET_VERTEX_SHADER, 0x144);
    aim(21, NULL);
    for (kind = 0; kind < COUNT(slopes); kind++) {
        stage(0, 17, 3);
        for (i = 0; i < 40; i++) {
            flat(slopes[kind], 1.0f + (float)(int)(i * 205) / 8192.0f);
            edge(kind);
        }
    }
    stage(0, 17, 2);
    /* 横だけに変わる遠近の値。 */
    for (i = 0; i < 100; i++) {
        float w = real(0.75f) + 1.0f;
        float u = real(1);
        corner(0, 0, 0, w, u, 0);
        corner(1, 24, 0, real(0.75f) + 1.0f, real(4), 0);
        corner(2, 0, 24, w, u, 0);
        column = below(12);
        row = below(8);
        edge(16);
    }
    put("d3d8log: end\r\n");
    ExitProcess(42);
}
