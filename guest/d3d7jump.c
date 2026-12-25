/*
 * ソフトウェアの装置が奥行きで割るときの、隣の画素で rhw が何倍にも変わる帯と、図形ごとの rhw の揃え方。
 *
 * どの図形も u・rhw と v・rhw がどこでも同じ値なので、画素の値は 1 ÷ rhw の端数だけで決まる。画素の値はテクスチャの列 (下の 10 ビット) と
 * 行 (次の 10 ビット)。
 */
#include "d3d7soft.h"

int _fltused = 0;

#define SIDE 64
#define TEXELS 1024
#define POINTS 1
#define STRIP 5
#define FAN 6

static struct corner corners[6];

static void corner_at(DWORD i, float x, float y, float rhw) {
    corners[i].x = x;
    corners[i].y = y;
    corners[i].z = 0.5f;
    corners[i].rhw = rhw;
    corners[i].diffuse = 0xffffffffu;
    corners[i].specular = 0xff000000u;
    corners[i].u = 0.5f / rhw;
    corners[i].v = 0.4375f / rhw;
}

static void shown(const char *kind, DWORD at, DWORD shape, DWORD count) {
    put(kind);
    put(" ");
    digits(at);
    word("hr", (DWORD)soft_draw(shape, corners, count));
    soft_dump(soft_target, SIDE, 4, EMPTY);
    put("\r\n");
}

static void *grid(void) {
    void *texture = made(&SOFT_COLOR, TEXTURE | SYSTEM, TEXELS, TEXELS);
    BYTE *pixels = open_pixels(texture);
    DWORD x;
    DWORD y;
    for (y = 0; y < TEXELS; y++) {
        DWORD *row = (DWORD *)(pixels + y * got[4]);
        for (x = 0; x < TEXELS; x++) {
            row[x] = 0x00a00000u | y << 10 | x;
        }
    }
    close_pixels(texture);
    return texture;
}

/* 縦の辺の両端の rhw。向かいの頂点は 1。 */
static const float SMALL[][2] = {{0.001953125f, 0.015625f}, {0.0034f, 0.033f}, {0.0101f, 0.057f}, {0.025f, 0.11f}};
#define SMALL_COUNT (sizeof SMALL / sizeof SMALL[0])

/* 線の両端の rhw。 */
static const float ENDS[][2] = {{1.0f, 1.0f}, {0.5f, 0.25f}, {0.75f, 0.75f}, {2.0f, 1.0f}, {4.0f, 8.0f}, {1.25f, 0.3f}};
#define ENDS_COUNT (sizeof ENDS / sizeof ENDS[0])

static const float DOTS[] = {0.25f, 0.6f, 1.0f, 1.0625f, 2.0f, 3.0f, 700.0f};
#define DOTS_COUNT (sizeof DOTS / sizeof DOTS[0])

/* 二つの三角形の頂点の rhw。 */
static const float PAIRS[][6] = {{1.0f, 0.75f, 0.625f, 3.0f, 2.0f, 2.5f}, {0.3f, 0.2f, 0.25f, 0.9f, 0.7f, 0.8f}};
#define PAIRS_COUNT (sizeof PAIRS / sizeof PAIRS[0])

static void rows_of(DWORD at) {
    corner_at(0, 0.0f, 0.0f, SMALL[at][0]);
    corner_at(1, 63.0f, 0.0f, 1.0f);
    corner_at(2, 0.0f, 31.0f, SMALL[at][1]);
    shown("rises", at, TRIANGLES, 3);
    corner_at(0, 63.0f, 0.0f, SMALL[at][0]);
    corner_at(1, 63.0f, 31.0f, SMALL[at][1]);
    corner_at(2, 0.0f, 0.0f, 1.0f);
    shown("falls", at, TRIANGLES, 3);
}

static void pairs_of(DWORD at) {
    static const float X[6] = {1.0f, 30.0f, 1.0f, 33.0f, 62.0f, 33.0f};
    static const float Y[6] = {1.0f, 1.0f, 9.0f, 1.0f, 1.0f, 9.0f};
    static const float ROUND_X[4] = {1.0f, 30.0f, 40.0f, 2.0f};
    static const float ROUND_Y[4] = {1.0f, 2.0f, 11.0f, 12.0f};
    static const float ZIG_X[4] = {1.0f, 30.0f, 2.0f, 40.0f};
    static const float ZIG_Y[4] = {1.0f, 2.0f, 12.0f, 11.0f};
    DWORD i;
    for (i = 0; i < 6; i++) {
        corner_at(i, X[i], Y[i], PAIRS[at][i]);
    }
    shown("list", at, TRIANGLES, 6);
    for (i = 0; i < 4; i++) {
        corner_at(i, ROUND_X[i], ROUND_Y[i], PAIRS[at][i]);
    }
    shown("fan", at, FAN, 4);
    for (i = 0; i < 4; i++) {
        corner_at(i, ZIG_X[i], ZIG_Y[i], PAIRS[at][i]);
    }
    shown("strip", at, STRIP, 4);
}

static void thin_of(void) {
    DWORD i;
    for (i = 0; i < ENDS_COUNT; i++) {
        corner_at(0, 2.0f, 3.0f, ENDS[i][0]);
        corner_at(1, 60.0f, 9.0f, ENDS[i][1]);
        shown("line", i, LINES, 2);
    }
    for (i = 0; i < DOTS_COUNT; i++) {
        corner_at(0, 5.0f, 6.0f, DOTS[i]);
        shown("point", i, POINTS, 1);
    }
    corner_at(0, 5.0f, 6.0f, 1.0f);
    corner_at(1, 9.0f, 6.0f, 4.0f);
    corner_at(2, 14.0f, 6.0f, 0.5f);
    shown("points", 0, POINTS, 3);
    corner_at(3, 50.0f, 20.0f, 0.25f);
    shown("lines", 0, LINES, 4);
    corner_at(0, 5.0f, 30.0f, 1.0f);
    corner_at(1, 50.0f, 32.0f, 4.0f);
    corner_at(2, 14.0f, 50.0f, 0.5f);
    set(8, 2);
    shown("edges", 0, TRIANGLES, 3);
    set(8, 1);
    shown("corners", 0, TRIANGLES, 3);
    set(8, 3);
}

void entry(void) {
    void *texture;
    DWORD at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7jump: start\r\n");
    soft_begin();
    texture = grid();
    soft_open(SIDE, 0);
    ((STAGE)SLOT(soft_device, 37))(soft_device, 0, 1, 2);
    ((CALL3)SLOT(soft_device, 35))(soft_device, 0, texture);
    for (at = 0; at < SMALL_COUNT; at++) {
        rows_of(at);
    }
    for (at = 0; at < PAIRS_COUNT; at++) {
        pairs_of(at);
    }
    thin_of();
    ((CALL3)SLOT(soft_device, 35))(soft_device, 0, NULL);
    soft_close();
    release(texture);
    soft_end();
    put("d3d7jump: exit\r\n");
    ExitProcess(42);
}
