/*
 * ソフトウェアの装置が奥行きで割るときの端数。
 *
 * `share` の三角形は、u・rhw と v・rhw がどこでも同じ値なので、画素の値は 1 ÷ rhw の端数だけで決まる。`even` の三角形は rhw がどこでも同じ値なので、
 * u・rhw の歩みの端数だけで決まる。画素の値はテクスチャの列 (下の 10 ビット) と行 (次の 10 ビット)。
 */
#include "d3d7soft.h"

int _fltused = 0;

#define SIDE 64
#define TEXELS 1024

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
    float least;
};

static const struct depths DEPTHS[] = {
    {"near", {1.0f, 0.25f, 2.0f}, 0.25f},       {"steep", {0.0078125f, 1.0f, 0.5f}, 0.0078125f}, {"gentle", {1.0f, 1.5f, 1.0f}, 1.0f},
    {"triple", {3.0f, 0.75f, 6.0f}, 0.75f},     {"large", {1024.0f, 8.0f, 128.0f}, 8.0f},        {"odd", {1000.0f, 10.0f, 100.0f}, 10.0f},
};
#define DEPTH_COUNT (sizeof DEPTHS / sizeof DEPTHS[0])

/* rhw の最小の値で割ると、テクスチャを何周するか (u と v)。 */
static const float TURNS[][2] = {{64.0f, 63.0f}, {47.0f, 37.0f}};
#define TURN_COUNT (sizeof TURNS / sizeof TURNS[0])

static const float EVEN[] = {1.0f, 1.5f, 0.75f, 1000.0f};
#define EVEN_COUNT (sizeof EVEN / sizeof EVEN[0])

static struct corner corners[3];

static void place(const struct figure *figure) {
    DWORD i;
    for (i = 0; i < 3; i++) {
        corners[i].x = figure->at[i][0];
        corners[i].y = figure->at[i][1];
        corners[i].z = 0.5f;
        corners[i].diffuse = 0xffffffffu;
        corners[i].specular = 0xff000000u;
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

void entry(void) {
    static const float ACROSS[3] = {0.0f, 3.0f, 1.0f};
    static const float DOWN[3] = {0.0f, -2.0f, 0.6875f};
    static const char *const TURN_NAMES[TURN_COUNT] = {"whole", "part"};
    static const char *const EVEN_NAMES[EVEN_COUNT] = {"one", "half", "quarter", "large"};
    void *texture;
    DWORD kind;
    DWORD turn;
    DWORD figure;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7near: start\r\n");
    soft_begin();
    texture = grid();
    soft_open(SIDE, 0);
    ((STAGE)SLOT(soft_device, 37))(soft_device, 0, 1, 2);
    ((CALL3)SLOT(soft_device, 35))(soft_device, 0, texture);
    for (turn = 0; turn < TURN_COUNT; turn++) {
        for (kind = 0; kind < DEPTH_COUNT; kind++) {
            for (figure = 0; figure < FIGURE_COUNT; figure++) {
                place(&FIGURES[figure]);
                for (i = 0; i < 3; i++) {
                    corners[i].rhw = DEPTHS[kind].rhw[i];
                    corners[i].u = TURNS[turn][0] * DEPTHS[kind].least / DEPTHS[kind].rhw[i];
                    corners[i].v = TURNS[turn][1] * DEPTHS[kind].least / DEPTHS[kind].rhw[i];
                }
                put("share ");
                shown(TURN_NAMES[turn], DEPTHS[kind].name, &FIGURES[figure]);
            }
        }
    }
    for (kind = 0; kind < EVEN_COUNT; kind++) {
        for (figure = 0; figure < FIGURE_COUNT; figure++) {
            place(&FIGURES[figure]);
            for (i = 0; i < 3; i++) {
                corners[i].rhw = EVEN[kind];
                corners[i].u = ACROSS[i];
                corners[i].v = DOWN[i];
            }
            shown("even", EVEN_NAMES[kind], &FIGURES[figure]);
        }
    }
    ((CALL3)SLOT(soft_device, 35))(soft_device, 0, NULL);
    soft_close();
    release(texture);
    soft_end();
    put("d3d7near: exit\r\n");
    ExitProcess(42);
}
