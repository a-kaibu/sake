/*
 * Direct3D 9 の固定機能で変換する頂点 (d3d9)。XYZ と DIFFUSE と TEX1 の頂点を、ワールド・ビュー・射影の行列で、光も霧も無しで
 * 32×16 の描く先に描き、黒でない画素の位置と色を書く。単位行列、画素の座標の正射影、端数のある行列、同次座標の一定な射影、面の外へ出る三角形を測る。
 */
#include "d3d9target.h"

#define CX 32u
#define CY 16u
#define LIMIT 96u

static void dump(const char *name) {
    static DWORD places[LIMIT], colors[LIMIT];
    DWORD pitch, x, y, used = 0;
    const BYTE *bits = read_target(&pitch);
    for (y = 0; y < CY; y++) {
        for (x = 0; x < CX; x++) {
            DWORD color = word_at(bits, pitch, x, y) & 0xFFFFFFu;
            if (color != 0 && used < LIMIT) {
                places[used] = y << 16 | x;
                colors[used] = color;
                used++;
            }
        }
    }
    close_target();
    d3d_words(name, used, places, used);
    d3d_words(" colors", used, colors, used);
}

typedef struct {
    float x, y, z;
    DWORD color;
    float u, v;
} SPOT;

static float world[16], view[16], projection[16];

static void identity(float *to) {
    DWORD i;
    for (i = 0; i < 16; i++) {
        to[i] = (i % 5 == 0) ? 1.0f : 0.0f;
    }
}

static void apply(void) {
    SLOT(CALL2, dev, DEVICE9_SET_TRANSFORM)(dev, 256, (DWORD)world);
    SLOT(CALL2, dev, DEVICE9_SET_TRANSFORM)(dev, 2, (DWORD)view);
    SLOT(CALL2, dev, DEVICE9_SET_TRANSFORM)(dev, 3, (DWORD)projection);
}

static void reset_matrices(void) {
    identity(world);
    identity(view);
    identity(projection);
}

/* 画素の座標 (左上が原点) を、そのまま画面の位置にする射影。z はそのまま。 */
static void pixels(float w) {
    identity(projection);
    projection[0] = w * 2.0f / CX;
    projection[5] = w * -2.0f / CY;
    projection[10] = w;
    projection[12] = -w;
    projection[13] = w;
    projection[15] = w;
}

static void triangle(const char *name, const float places[3][2], int mixed) {
    static const DWORD MIXED[3] = {0xFFFF0000u, 0xFF00FF00u, 0xFF0000FFu};
    SPOT list[3];
    DWORD i;
    for (i = 0; i < 3; i++) {
        list[i].x = places[i][0];
        list[i].y = places[i][1];
        list[i].z = 0.5f;
        list[i].color = mixed ? MIXED[i] : 0xFF80C0FFu;
        list[i].u = i == 1 ? 1.0f : 0.0f;
        list[i].v = i == 2 ? 1.0f : 0.0f;
    }
    apply();
    SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, 0x142u);
    clear_target(0xFF000000u);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    line(name, SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, 4, 1, (DWORD)list, sizeof(SPOT)));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    dump(" pixels");
}

/* 色や座標の無い形 `fvf` の、端数の位置の三角形。 */
static void bare(DWORD fvf) {
    static DWORD words[3 * 6];
    static const float PLACES[3][2] = {{2.3f, 2.7f}, {20.9f, 3.1f}, {5.55f, 13.35f}};
    union {
        float f;
        DWORD d;
    } wide;
    DWORD i, used = 0;
    for (i = 0; i < 3; i++) {
        wide.f = PLACES[i][0];
        words[used++] = wide.d;
        wide.f = PLACES[i][1];
        words[used++] = wide.d;
        wide.f = 0.5f;
        words[used++] = wide.d;
        if (fvf & 0x40u) {
            words[used++] = 0xFF80C0FFu;
        }
        if (fvf & 0x100u) {
            wide.f = i == 1 ? 1.0f : 0.0f;
            words[used++] = wide.d;
            wide.f = i == 2 ? 1.0f : 0.0f;
            words[used++] = wide.d;
        }
    }
    apply();
    line("form", fvf);
    SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, fvf);
    clear_target(0xFF000000u);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    line("drawn", SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, 4, 1, (DWORD)words, used / 3 * 4));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    dump(" pixels");
}

static const float PIXEL[3][2] = {{2, 2}, {20, 3}, {5, 13}};
static const float FRACTION[3][2] = {{2.3f, 2.7f}, {20.9f, 3.1f}, {5.55f, 13.35f}};
static const float OUTSIDE[3][2] = {{-9, -5}, {40, 3}, {5, 22}};
static const float CLIP[3][2] = {{-0.875f, 0.75f}, {0.25f, 0.625f}, {-0.6875f, -0.625f}};

static void scenes(void) {
    DWORD mixed;
    for (mixed = 0; mixed < 2; mixed++) {
        line("mixed", mixed);
        reset_matrices();
        triangle("identity", CLIP, (int)mixed);
        pixels(1.0f);
        triangle("ortho", PIXEL, (int)mixed);
        triangle("ortho.fraction", FRACTION, (int)mixed);
        triangle("ortho.outside", OUTSIDE, (int)mixed);
        pixels(3.0f);
        triangle("w3", FRACTION, (int)mixed);
        pixels(1.0f);
        world[0] = 1.3f;
        world[5] = 0.7f;
        world[12] = 0.37f;
        world[13] = 1.91f;
        view[12] = -0.21f;
        view[13] = 0.43f;
        triangle("world.view", FRACTION, (int)mixed);
        world[1] = 0.17f;
        world[4] = -0.23f;
        triangle("rotated", FRACTION, (int)mixed);
        reset_matrices();
    }
    pixels(1.0f);
    bare(0x002u);
    bare(0x042u);
    bare(0x102u);
    reset_matrices();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9xyz: start\r\n");
    open_device(CX, CY);
    render_state(7, 0);
    render_state(137, 0);
    render_state(22, 1);
    scenes();
    close_device();
    put("d3d9xyz: end\r\n");
    ExitProcess(42);
}
