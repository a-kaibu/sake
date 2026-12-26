/*
 * Direct3D 5・6 のソフトウェアの装置の光: 光の記述の大きさ・種類・距離による弱まり・材料の鏡面の強さ・頂点の位置と法線・行列を変えながら、
 * 点を一つずつ描いて、赤で鏡面、緑で拡散の明るさを読む。
 */
#include "d3d6.h"

int _fltused = 0;

#define SIDE 4

static void *view;
static void *material;
static void *light;
static DWORD seed = 0x2f6e2b1u;

/* `low` から `high` まで、16 分の 1 刻みの値。 */
static float pick(LONG low, LONG high) {
    seed = seed * 0x41c64e6du + 0x3039u;
    return (float)(low + (LONG)((seed >> 16) % (DWORD)(high - low + 1))) / 16.0f;
}

/* 点を一つ描いて、描かれた画素の色を書く。 */
static void shown(DWORD version, const float *vertex) {
    static const DWORD FORMS[2] = {1, 0x112};
    BYTE *pixels = open_pixels(target);
    DWORD i;
    DWORD hr;
    for (i = 0; i < SIDE * SIDE; i++) {
        store(pixels + i / SIDE * got[4] + i % SIDE * 4, 4, 0xff);
    }
    close_pixels(target);
    DEVICE(begin_scene)(device);
    hr = (DWORD)DEVICE(draw_primitive)(device, 1, FORMS[version], vertex, 1, 0);
    DEVICE(end_scene)(device);
    if (hr != 0) {
        word("draw", hr);
    }
    pixels = open_pixels(target);
    for (i = 0; i < SIDE * SIDE; i++) {
        DWORD color = load(pixels + i / SIDE * got[4] + i % SIDE * 4, 4);
        if (color != 0xff) {
            put(" ");
            digits(color >> 16 & 0xff);
            digits(color >> 8 & 0xff);
            digits(color & 0xff);
        }
    }
    close_pixels(target);
}

/* 強さ `power` の材料。拡散は緑、鏡面は赤だけ。 */
static void shining(float power) {
    DWORD given[20];
    DWORD i;
    for (i = 0; i < 20; i++) {
        given[i] = 0;
    }
    given[0] = 80;
    given[2] = bits_of(1.0f);
    given[9] = bits_of(1.0f);
    given[17] = bits_of(power);
    given[19] = 1;
    MATERIAL(material, set_material)(material, given);
}

/* 光一つと、頂点四つ。`moved` なら、位置と向きを行列で動かす。 */
static void one(DWORD version, DWORD kind, DWORD size, DWORD moved) {
    float vertex[8];
    DWORD given[20];
    DWORD i;
    DWORD k;
    DWORD m;
    for (i = 0; i < 20; i++) {
        given[i] = 0;
    }
    given[0] = size;
    given[1] = kind;
    given[2] = given[3] = given[4] = given[5] = bits_of(1.0f);
    given[6] = bits_of(pick(-24, 24));
    given[7] = bits_of(pick(-24, 24));
    given[8] = bits_of(pick(-48, 8));
    given[9] = bits_of(pick(-8, 8));
    given[10] = bits_of(pick(-8, 8));
    given[11] = bits_of(pick(4, 24));
    given[12] = bits_of(pick(16, 128));
    given[13] = bits_of(pick(1, 40));
    given[14] = bits_of(pick(0, 16));
    given[15] = bits_of(pick(0, 16));
    given[16] = bits_of(pick(0, 8));
    given[17] = bits_of(pick(1, 16));
    given[18] = bits_of(pick(16, 48));
    given[19] = 1;
    put(kind == 1 ? "point" : kind == 2 ? "spot" : "along");
    put(size == 76 ? " first" : " second");
    if (moved != 0) {
        for (m = 1; m <= 2; m++) {
            float matrix[16];
            for (i = 0; i < 16; i++) {
                matrix[i] = i % 5 == 0 ? pick(8, 24) : i < 12 && i % 4 != 3 ? pick(-6, 6) : i >= 12 && i < 15 ? pick(-4, 4) : 0.0f;
            }
            matrix[15] = 1.0f;
            matrix[2] = matrix[6] = 0.0f;
            matrix[14] = pick(0, 4);
            matrix[10] = 0.5f;
            DEVICE(set_transform)(device, m, matrix);
        }
        put(" moved");
    }
    ON(LIGHT, light, set_light)(light, given);
    for (k = 0; k < 4; k++) {
        float power = pick(4, 192);
        shining(power);
        vertex[0] = pick(-12, 12);
        vertex[1] = pick(-12, 12);
        vertex[2] = pick(1, 15);
        vertex[3] = pick(-12, 12);
        vertex[4] = pick(-12, 12);
        vertex[5] = pick(-24, 0);
        vertex[6] = vertex[7] = 0.0f;
        shown(version, vertex);
    }
    put("\r\n");
}

static void version_of(DWORD version) {
    static const DWORD KINDS[6][2] = {{1, 76}, {1, 80}, {2, 76}, {2, 80}, {3, 76}, {3, 80}};
    static const DWORD BOX[11] = {44, 0, 0, SIDE, SIDE, 0xbf800000u, 0x3f800000u, 0x40000000u, 0x40000000u, 0, 0x3f800000u};
    static const float WIDE[16] = {0.25f, 0, 0, 0, 0, 0.25f, 0, 0, 0, 0, 0.5f, 0, 0, 0, 0, 1.0f};
    DWORD handle = 0;
    DWORD i;
    DWORD k;
    open_version(version, SIDE);
    put(at->name);
    put("\r\n");
    DEVICE(set_render_state)(device, 22, 1);
    DEVICE(set_render_state)(device, 29, 1);
    ROOT(create_viewport)(root3d, &view, NULL);
    ROOT(create_material)(root3d, &material, NULL);
    ROOT(create_light)(root3d, &light, NULL);
    DEVICE(add_viewport)(device, view);
    VIEW(view, set_viewport2)(view, BOX);
    DEVICE(set_current_viewport)(device, view);
    shining(8.0f);
    MATERIAL(material, get_handle)(material, device, &handle);
    DEVICE(set_light_state)(device, 1, handle);
    DEVICE(set_transform)(device, 3, WIDE);
    VIEW(view, add_light)(view, light);
    for (k = 0; k < 6; k++) {
        for (i = 0; i < 40; i++) {
            one(version, KINDS[k][0], KINDS[k][1], 0);
        }
    }
    for (k = 0; k < 6; k++) {
        for (i = 0; i < 20; i++) {
            one(version, KINDS[k][0], KINDS[k][1], 1);
        }
    }
    VIEW(view, delete_light)(view, light);
    word("end", release(view));
    word("end", release(light));
    word("end", release(material));
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6shine: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    end_all();
    put("d3d6shine: exit\r\n");
    ExitProcess(42);
}
