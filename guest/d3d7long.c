/*
 * ソフトウェアの装置が長い横の並びを塗るときの、奥行きで割るテクスチャの座標と、霧の色の歩み。
 * テクスチャの座標は何周もさせて、1 画素あたりのずれを細かく読む。霧は拡散光を黒にして、霧の色の側だけを読む。
 */
#include "d3d7soft.h"

int _fltused = 0;

#define SIDE 64
#define TEXELS 256

struct figure {
    const char *name;
    float at[3][2];
};

static const struct figure FIGURES[] = {
    {"left", {{0.0f, 0.0f}, {63.0f, 0.0f}, {0.0f, 7.0f}}},
    {"right", {{63.0f, 16.0f}, {63.0f, 22.0f}, {0.5f, 16.25f}}},
    {"wedge", {{3.25f, 32.5f}, {60.0f, 30.0f}, {31.0f, 36.0f}}},
};
#define FIGURE_COUNT (sizeof FIGURES / sizeof FIGURES[0])

struct depths {
    const char *name;
    float rhw[3];
};

static const struct depths DEPTHS[] = {
    {"near", {1.0f, 0.25f, 2.0f}},
    {"steep", {0.01f, 1.0f, 0.5f}},
    {"gentle", {1.0f, 1.5f, 1.0f}},
    {"large", {1000.0f, 10.0f, 100.0f}},
};
#define DEPTH_COUNT (sizeof DEPTHS / sizeof DEPTHS[0])

struct haze {
    const char *name;
    DWORD color;
    BYTE at[3];
};

static const struct haze HAZES[] = {
    {"falling", 0x00ffffffu, {0xff, 0x00, 0x80}}, {"rising", 0x00ff0102u, {0x00, 0xff, 0x40}}, {"flat", 0x007f4020u, {0x80, 0x81, 0x7f}}, {"slow", 0x0003ff80u, {0x10, 0x12, 0xf0}},
    {"level", 0x00ff8001u, {0x33, 0x33, 0x33}}, {"halves", 0x00806020u, {0x40, 0xc0, 0x00}}, {"odd", 0x00f1c505u, {0x7b, 0x05, 0xd3}}, {"other", 0x00112233u, {0xe7, 0x9a, 0x01}},
};
#define HAZE_COUNT (sizeof HAZES / sizeof HAZES[0])

static struct corner corners[3];

static void place(const struct figure *figure) {
    DWORD i;
    for (i = 0; i < 3; i++) {
        corners[i].x = figure->at[i][0];
        corners[i].y = figure->at[i][1];
        corners[i].z = 0.5f;
        corners[i].rhw = 1.0f;
        corners[i].diffuse = 0xff000000u;
        corners[i].specular = 0xff000000u;
        corners[i].u = 0.0f;
        corners[i].v = 0.0f;
    }
}

static void shown(const char *kind, const char *name, const struct figure *figure) {
    put(kind);
    put(" ");
    put(name);
    put(" ");
    put(figure->name);
    word("hr", (DWORD)soft_draw(TRIANGLES, corners, 3));
    soft_dump(soft_target, SIDE, 4, EMPTY);
    put("\r\n");
}

static void *ramp(void) {
    void *texture = made(&SOFT_COLOR, TEXTURE | SYSTEM, TEXELS, TEXELS);
    BYTE *pixels = open_pixels(texture);
    DWORD x;
    DWORD y;
    for (y = 0; y < TEXELS; y++) {
        DWORD *row = (DWORD *)(pixels + y * got[4]);
        for (x = 0; x < TEXELS; x++) {
            row[x] = 0x00aa0000u | y << 8 | x;
        }
    }
    close_pixels(texture);
    return texture;
}

void entry(void) {
    static const float ACROSS[3] = {0.0f, 4.0f, 1.0f};
    static const float DOWN[3] = {0.0f, -3.0f, 2.0f};
    void *texture;
    DWORD kind;
    DWORD figure;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7long: start\r\n");
    soft_begin();
    texture = ramp();
    soft_open(SIDE, 0);
    ((STAGE)SLOT(soft_device, 37))(soft_device, 0, 1, 2);
    ((CALL3)SLOT(soft_device, 35))(soft_device, 0, texture);
    for (kind = 0; kind < DEPTH_COUNT; kind++) {
        for (figure = 0; figure < FIGURE_COUNT; figure++) {
            place(&FIGURES[figure]);
            for (i = 0; i < 3; i++) {
                corners[i].rhw = DEPTHS[kind].rhw[i];
                corners[i].u = ACROSS[i];
                corners[i].v = DOWN[i];
            }
            shown("texture", DEPTHS[kind].name, &FIGURES[figure]);
        }
    }
    ((CALL3)SLOT(soft_device, 35))(soft_device, 0, NULL);
    ((STAGE)SLOT(soft_device, 37))(soft_device, 0, 1, 4);
    set(28, 1);
    for (kind = 0; kind < HAZE_COUNT; kind++) {
        set(34, HAZES[kind].color);
        for (figure = 0; figure < FIGURE_COUNT; figure++) {
            place(&FIGURES[figure]);
            for (i = 0; i < 3; i++) {
                corners[i].specular = (DWORD)HAZES[kind].at[i] << 24;
            }
            shown("fog", HAZES[kind].name, &FIGURES[figure]);
        }
    }
    soft_close();
    release(texture);
    soft_end();
    put("d3d7long: exit\r\n");
    ExitProcess(42);
}
