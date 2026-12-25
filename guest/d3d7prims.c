/*
 * ソフトウェアの装置の、点のリストと帯と扇。色を決める頂点、カリングの向き、半端な頂点の数、点の丸めと切り取り、索引つきの描画。
 */
#include "d3d7soft.h"

int _fltused = 0;

#define SIDE 32
#define POINTS 1
#define PATH 3
#define STRIP 5
#define FAN 6

typedef HRESULT(WINAPI *INDEXED)(void *self, DWORD kind, DWORD fvf, const void *vertices, DWORD count, const WORD *indices, DWORD index_count, DWORD flags);

/* D3DFVF_XYZ | D3DFVF_DIFFUSE。 */
struct spot {
    float x;
    float y;
    float z;
    DWORD diffuse;
};

static struct corner corners[12];

static const DWORD COLORS[] = {0xffff0000u, 0xff00ff00u, 0xff0000ffu, 0xffffff00u, 0xff00ffffu, 0xffff00ffu, 0xff808080u, 0xffff8040u, 0xff40ff80u, 0xff8040ffu, 0xffc0c0c0u, 0xff204060u};

static void at(DWORD i, float x, float y, float z) {
    corners[i].x = x;
    corners[i].y = y;
    corners[i].z = z;
    corners[i].rhw = 1.0f;
    corners[i].diffuse = COLORS[i];
    corners[i].specular = 0xff000000u;
    corners[i].u = 0.0f;
    corners[i].v = 0.0f;
}

static void begin(void) {
    ((CLEAR)SLOT(soft_device, 10))(soft_device, 0, NULL, soft_depth != NULL ? 3 : 1, EMPTY, 1.0f, 0);
    ((CALL1)SLOT(soft_device, 5))(soft_device);
}

static void shown(HRESULT hr) {
    word("hr", (DWORD)hr);
    soft_dump(soft_target, SIDE, 4, EMPTY);
    put("\r\n");
}

static void done(HRESULT hr) {
    ((CALL1)SLOT(soft_device, 6))(soft_device);
    shown(hr);
}

static void named(const char *kind, DWORD first, DWORD second, DWORD third) {
    put(kind);
    put(" ");
    digits(first);
    put(" ");
    digits(second);
    put(" ");
    digits(third);
}

static void round_corners(void) {
    at(0, 2.0f, 3.0f, 0.5f);
    at(1, 14.0f, 1.0f, 0.5f);
    at(2, 26.0f, 4.0f, 0.5f);
    at(3, 28.0f, 10.0f, 0.5f);
    at(4, 12.0f, 14.0f, 0.5f);
    at(5, 1.0f, 9.0f, 0.5f);
}

static void zigzag(void) {
    at(0, 2.0f, 2.0f, 0.5f);
    at(1, 3.0f, 12.0f, 0.5f);
    at(2, 11.0f, 3.0f, 0.5f);
    at(3, 13.0f, 14.0f, 0.5f);
    at(4, 21.0f, 1.0f, 0.5f);
    at(5, 25.0f, 11.0f, 0.5f);
}

static void shapes(void) {
    /* 三角形の並びは、渡した 8 個の次の索引まで読む。 */
    static const WORD ORDER[] = {5, 4, 3, 2, 1, 0, 2, 4, 0};
    static const DWORD KINDS[] = {POINTS, LINES, PATH, TRIANGLES, STRIP, FAN};
    DWORD shade;
    DWORD cull;
    DWORD count;
    DWORD i;
    for (shade = 1; shade < 3; shade++) {
        set(9, shade);
        for (cull = 1; cull < 4; cull++) {
            set(22, cull);
            round_corners();
            named("fan", shade, cull, 6);
            shown(soft_draw(FAN, corners, 6));
            zigzag();
            named("strip", shade, cull, 6);
            shown(soft_draw(STRIP, corners, 6));
        }
        set(22, 1);
        for (i = 0; i < sizeof KINDS / sizeof KINDS[0]; i++) {
            round_corners();
            named("indexed", shade, KINDS[i], 8);
            begin();
            done(((INDEXED)SLOT(soft_device, 26))(soft_device, KINDS[i], 0x1c4, corners, 6, ORDER, 8, 0));
        }
    }
    for (i = 0; i < sizeof KINDS / sizeof KINDS[0]; i++) {
        for (count = 0; count < 6; count++) {
            round_corners();
            named("count", KINDS[i], count, 0);
            shown(soft_draw(KINDS[i], corners, count));
        }
    }
}

static void points(DWORD deep) {
    at(0, 3.25f, 3.25f, 0.5f);
    at(1, 6.5f, 3.5f, -0.25f);
    at(2, 9.75f, 3.75f, 1.25f);
    at(3, 12.46875f, 3.53125f, 0.0f);
    at(4, 15.49f, 3.51f, 1.0f);
    at(5, -0.5f, 8.0f, 0.5f);
    at(6, -0.4375f, 10.0f, 0.5f);
    at(7, 31.5f, 12.0f, 0.5f);
    at(8, 31.4375f, 14.0f, 0.5f);
    at(9, 4.0f, -0.4375f, 0.5f);
    at(10, 8.0f, 31.4375f, 0.5f);
    at(11, -40.0f, 500.0f, 0.5f);
    named("points", deep, 0, 12);
    shown(soft_draw(POINTS, corners, 12));
}

static struct spot spots[6];

static void spot_at(DWORD i, float x, float y, float z) {
    spots[i].x = x;
    spots[i].y = y;
    spots[i].z = z;
    spots[i].diffuse = COLORS[i];
}

static void projected(void) {
    static const DWORD KINDS[] = {POINTS, PATH, STRIP, FAN};
    DWORD i;
    set(137, 0);
    for (i = 0; i < sizeof KINDS / sizeof KINDS[0]; i++) {
        spot_at(0, -0.75f, -0.5f, 0.5f);
        spot_at(1, -0.25f, 0.75f, 0.25f);
        spot_at(2, 0.5f, 0.625f, 0.75f);
        spot_at(3, 0.875f, -0.125f, 0.5f);
        spot_at(4, 0.25f, -0.875f, 1.0f);
        spot_at(5, -0.5f, -0.75f, 0.0f);
        named("projected", KINDS[i], 0, 6);
        begin();
        done(((DRAW)SLOT(soft_device, 25))(soft_device, KINDS[i], 0x42, spots, 6, 0));
        spot_at(1, -0.25f, 0.75f, -0.5f);
        spot_at(3, 0.875f, -0.125f, 1.5f);
        spot_at(4, 1.5f, -0.875f, 0.5f);
        named("projected", KINDS[i], 1, 6);
        begin();
        done(((DRAW)SLOT(soft_device, 25))(soft_device, KINDS[i], 0x42, spots, 6, 0));
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7prims: start\r\n");
    soft_begin();
    soft_open(SIDE, 0);
    shapes();
    points(0);
    projected();
    soft_close();
    soft_open(SIDE, 16);
    set(7, 1);
    points(16);
    set(136, 0);
    points(17);
    soft_close();
    soft_end();
    put("d3d7prims: exit\r\n");
    ExitProcess(42);
}
