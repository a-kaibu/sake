/*
 * Direct3D 9 の点の画素 (d3d9)。XYZRHW と DIFFUSE の頂点一つを、大きさを変えて 32×16 の描く先に描き、黒でない画素の位置と色を書く。
 * 描く先の外にかかる中心、半端な中心、1 より小さい大きさと大きい大きさ、大きさの下限と上限を測る。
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

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9dots: start\r\n");
    open_device(CX, CY);
    render_state(7, 0);
    render_state(137, 0);
    render_state(22, 1);
    points();
    close_device();
    put("d3d9dots: end\r\n");
    ExitProcess(42);
}
