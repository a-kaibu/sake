/*
 * Direct3D 9 の点と線の画素 (d3d9)。XYZRHW と DIFFUSE の頂点を、テクスチャ無し・混ぜ無しで 32×16 の描く先に描き、黒でない画素の位置と色を書く。
 * 整数と半端の端、両向き、急な傾き、描く先の外、長さ 0、続く線、色の補間、LASTPIXEL、点の大きさを測る。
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

static void lines(const char *name, DWORD kind, DWORD count, const CORNER *list, DWORD vertices) {
    clear_target(0xFF000000u);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    line(name, draw(kind, count, list, vertices));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    dump(" pixels");
}

static void one(const char *name, float ax, float ay, DWORD first, float bx, float by, DWORD second) {
    CORNER list[2];
    corner(&list[0], ax, ay, first, 0, 0);
    corner(&list[1], bx, by, second, 0, 0);
    lines(name, 2, 1, list, 2);
}

static void segments(void) {
    const DWORD white = 0xFFFFFFFFu, red = 0xFFFF0000u, blue = 0xFF0000FFu;
    one("flat", 2, 3, white, 10, 3, white);
    one("flat.back", 10, 5, white, 2, 5, white);
    one("upright", 4, 2, white, 4, 12, white);
    one("upright.back", 6, 12, white, 6, 2, white);
    one("diagonal", 1, 1, white, 12, 12, white);
    one("shallow", 1, 2, white, 20, 7, white);
    one("shallow.back", 20, 7, white, 1, 2, white);
    one("steep", 5, 1, white, 8, 14, white);
    one("halves", 2.5f, 3.5f, white, 11.5f, 3.5f, white);
    one("fractions", 2.25f, 2.75f, white, 10.75f, 6.25f, white);
    one("fractions.back", 10.75f, 6.25f, white, 2.25f, 2.75f, white);
    one("short", 3.2f, 3.2f, white, 3.4f, 3.3f, white);
    one("long.short", 3.6f, 3.0f, white, 4.4f, 3.0f, white);
    one("zero", 7, 7, white, 7, 7, white);
    one("outside", -5, 5, white, 40, 9, white);
    one("above", 3, -4, white, 9, 20, white);
    one("gone", -9, -9, white, -2, -3, white);
    one("gouraud", 0, 4, red, 31, 4, blue);
    one("gouraud.slope", 2, 2, red, 13, 9, blue);
    one("gouraud.cut", -8, 10, red, 24, 10, blue);
}

static void strips(void) {
    CORNER list[6];
    corner(&list[0], 2, 2, 0xFFFF0000u, 0, 0);
    corner(&list[1], 12, 2, 0xFF00FF00u, 0, 0);
    corner(&list[2], 12, 9, 0xFF0000FFu, 0, 0);
    corner(&list[3], 3, 13, 0xFFFFFFFFu, 0, 0);
    lines("strip", 3, 3, list, 4);
    lines("pair", 2, 2, list, 4);
    render_state(16, 0);
    one("no.last", 2, 3, 0xFFFFFFFFu, 10, 3, 0xFFFFFFFFu);
    lines("no.last.strip", 3, 3, list, 4);
    render_state(16, 1);
}

static void points(void) {
    CORNER list[6];
    DWORD size;
    union {
        float f;
        DWORD d;
    } wide;
    corner(&list[0], 2, 2, 0xFFFF0000u, 0, 0);
    corner(&list[1], 6.5f, 2.5f, 0xFF00FF00u, 0, 0);
    corner(&list[2], 10.49f, 2.51f, 0xFF0000FFu, 0, 0);
    corner(&list[3], 14.75f, 3.25f, 0xFFFFFFFFu, 0, 0);
    corner(&list[4], -0.4f, 8, 0xFFFFFF00u, 0, 0);
    corner(&list[5], 31.4f, 15.4f, 0xFF00FFFFu, 0, 0);
    lines("points", 1, 6, list, 6);
    for (size = 0; size < 3; size++) {
        wide.f = size == 0 ? 2.0f : (size == 1 ? 3.0f : 0.5f);
        render_state(154, wide.d);
        lines("points.sized", 1, 6, list, 6);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9line: start\r\n");
    open_device(CX, CY);
    render_state(7, 0);
    render_state(137, 0);
    render_state(22, 1);
    stage_state(0, 1, 2);
    stage_state(0, 2, 0);
    stage_state(0, 4, 2);
    stage_state(0, 5, 0);
    segments();
    strips();
    points();
    close_device();
    put("d3d9line: end\r\n");
    ExitProcess(42);
}
