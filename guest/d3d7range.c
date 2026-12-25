/*
 * 画面座標の頂点の z が 0 から 1 の外にある三角形・線・点を、ソフトウェアの装置がどこまで描くか。
 * 深度の面の有無・深度の試験 (ZENABLE)・切り取り (CLIPPING) の組で、描いた画素の色と深度を書く。
 */
#include "d3d7soft.h"

int _fltused = 0;

#define SIDE 8

struct depths {
    const char *name;
    float z[3];
};

static const struct depths DEPTHS[] = {
    {"-1", {-1.0f, -1.0f, -1.0f}}, {"-0.001", {-0.001f, -0.001f, -0.001f}}, {"0", {0.0f, 0.0f, 0.0f}}, {"0.5", {0.5f, 0.5f, 0.5f}}, {"1", {1.0f, 1.0f, 1.0f}}, {"1.001", {1.001f, 1.001f, 1.001f}}, {"2", {2.0f, 2.0f, 2.0f}}, {"-0.5/0.5/0.5", {-0.5f, 0.5f, 0.5f}}, {"0.5/1.5/0.5", {0.5f, 1.5f, 0.5f}}, {"0.5/1/1", {0.5f, 1.0f, 1.0f}}, {"1/1/1.5", {1.0f, 1.0f, 1.5f}}, {"-0.5/1.5/0.5", {-0.5f, 1.5f, 0.5f}},
};
#define DEPTH_COUNT (sizeof DEPTHS / sizeof DEPTHS[0])

/* 描画先の中の図形と、左の端を越える図形。 */
static const float PLACES[2][3][2] = {{{1.0f, 1.0f}, {6.0f, 1.0f}, {1.0f, 6.0f}}, {{-3.0f, 1.0f}, {6.0f, 2.0f}, {1.0f, 7.0f}}};
static const char *const PLACE_NAMES[2] = {"inside", "across"};
/* 三角形・線・点だけの三角形・辺だけの三角形。 */
static const char *const SHAPES[4] = {"solid", "line", "points", "edges"};
static const DWORD COLORS[3] = {0xffff0000u, 0xff00ff00u, 0xff0000ffu};

/* 左の端の外で切った三角形を、実機は端で止めず隣の行のメモリへも書く (-0.5/0.5/0.5 で三行目の終わりの画素が 7e007e になる) ので描かない。 */
static BOOL astray(DWORD shape, DWORD place, DWORD deep, const struct depths *depths) {
    return shape == 0 && place == 1 && deep != 0 && depths->z[0] == -0.5f;
}

static void shape_of(const char *name, DWORD shape, DWORD place, DWORD deep) {
    struct corner corners[3];
    DWORD at;
    DWORD i;
    set(8, shape == 2 ? 1 : shape == 3 ? 2 : 3);
    for (at = 0; at < DEPTH_COUNT; at++) {
        if (astray(shape, place, deep, &DEPTHS[at])) {
            continue;
        }
        for (i = 0; i < 3; i++) {
            corners[i].x = PLACES[place][i][0];
            corners[i].y = PLACES[place][i][1];
            corners[i].z = DEPTHS[at].z[i];
            corners[i].rhw = 1.0f;
            corners[i].diffuse = COLORS[i];
            corners[i].specular = 0;
            corners[i].u = corners[i].v = 0.0f;
        }
        put(name);
        put(" ");
        put(SHAPES[shape]);
        put(" ");
        put(PLACE_NAMES[place]);
        put(" ");
        put(DEPTHS[at].name);
        word("hr", (DWORD)soft_draw(shape == 1 ? LINES : TRIANGLES, corners, shape == 1 ? 2 : 3));
        soft_dump(soft_target, SIDE, 4, EMPTY);
        if (deep != 0) {
            put(" z");
            soft_dump(soft_depth, SIDE, deep / 8, deep == 32 ? 0xffffffffu : 0xffffu);
        }
        put("\r\n");
    }
}

static void device_of(const char *name, DWORD deep, DWORD tested, DWORD clipping) {
    DWORD shape;
    DWORD place;
    soft_open(SIDE, deep);
    set(7, tested);
    set(136, clipping);
    for (shape = 0; shape < 4; shape++) {
        for (place = 0; place < (clipping ? 2u : 1u); place++) {
            shape_of(name, shape, place, tested ? deep : 0);
        }
    }
    soft_close();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7range: start\r\n");
    soft_begin();
    device_of("none", 0, 0, 1);
    device_of("none/unclipped", 0, 0, 0);
    device_of("off", 16, 0, 1);
    device_of("on", 16, 1, 1);
    device_of("on/unclipped", 16, 1, 0);
    device_of("on32", 32, 1, 1);
    soft_end();
    put("d3d7range: exit\r\n");
    ExitProcess(42);
}
