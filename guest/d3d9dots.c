/*
 * Direct3D 9 の点の画素 (d3d9)。XYZRHW と DIFFUSE の頂点一つを、大きさを変えて 32×16 の描く先に描き、黒でない画素の位置と色を書く。
 * 描く先の外にかかる中心、半端な中心、1 より小さい大きさと大きい大きさ、大きさの下限と上限を測る。
 */
#include "d3d9target.h"

#define CX 32u
#define CY 16u
#define LIMIT 512u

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

/* 横 `x`、縦 `y` の点一つを大きさ `size` で描く。 */
static void dot(DWORD number, float x, float y, float size) {
    CORNER list[1];
    union {
        float f;
        DWORD d;
    } wide;
    wide.f = size;
    render_state(154, wide.d);
    corner(&list[0], x, y, 0xFFFFFFFFu, 0, 0);
    clear_target(0xFF000000u);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    line("case", number);
    line("drawn", draw(1, 1, list, 1));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    dump(" pixels");
}

static const float SIZES[] = {0.5f, 1.0f, 1.25f, 2.0f, 3.0f};
static const float ACROSS[] = {-2.0f, -1.25f, -1.0f, -0.75f, -0.5f, -0.4f, -0.25f, 0.0f, 10.25f, 10.5f, 10.75f, 31.0f, 31.25f, 31.5f, 31.75f, 32.0f, 32.5f, 33.0f};
static const float DOWN[] = {-1.0f, -0.5f, -0.25f, 15.25f, 15.5f, 16.0f};

static void points(void) {
    DWORD size, at, number = 0;
    for (size = 0; size < sizeof(SIZES) / sizeof(SIZES[0]); size++) {
        for (at = 0; at < sizeof(ACROSS) / sizeof(ACROSS[0]); at++) {
            dot(number++, ACROSS[at], 8.0f, SIZES[size]);
        }
        for (at = 0; at < sizeof(DOWN) / sizeof(DOWN[0]); at++) {
            dot(number++, 8.0f, DOWN[at], SIZES[size]);
        }
        dot(number++, -0.4f, -0.4f, SIZES[size]);
    }
}

/* 描画の状態 `index` を単精度の値 `value` にする。 */
static void real_state(DWORD index, float value) {
    union {
        float f;
        DWORD d;
    } wide;
    wide.f = value;
    render_state(index, wide.d);
}

/* 1 と 1.25 の間の大きさ、大きい大きさ、大きさの下限 (155) と上限 (166)。番号は 200 から。 */
static void bounds(void) {
    static const float NEAR_ONE[] = {1.0078125f, 1.125f};
    static const float LARGE[] = {7.5f, 64.0f, 100.0f};
    DWORD size, at, number = 200;
    for (size = 0; size < 2; size++) {
        dot(number++, -0.4f, 8.0f, NEAR_ONE[size]);
        dot(number++, 8.0f, -0.25f, NEAR_ONE[size]);
        dot(number++, 10.5f, 8.0f, NEAR_ONE[size]);
    }
    for (size = 0; size < 3; size++) {
        static const float AT[] = {10.25f, -3.0f, 45.0f};
        for (at = 0; at < 3; at++) {
            dot(number++, AT[at], 8.0f, LARGE[size]);
        }
    }
    real_state(155, 3.0f);
    dot(number++, -0.4f, 8.0f, 1.0f);
    dot(number++, 10.25f, 8.0f, 1.0f);
    real_state(155, 0.0f);
    dot(number++, 10.25f, 8.0f, 0.25f);
    dot(number++, -0.4f, 8.0f, 0.25f);
    dot(number++, 10.25f, 8.0f, 0.0f);
    real_state(155, 1.0f);
    real_state(166, 2.0f);
    dot(number++, 10.25f, 8.0f, 5.0f);
    real_state(166, 64.0f);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9dots: start\r\n");
    open_device(CX, CY);
    render_state(7, 0);
    render_state(137, 0);
    render_state(22, 1);
    points();
    bounds();
    close_device();
    put("d3d9dots: end\r\n");
    ExitProcess(42);
}
