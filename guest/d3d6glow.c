/*
 * Direct3D 5・6 のソフトウェアの装置の光の残り: 鏡面の強さを求める表の刻み、種類 4 と 5 の光、色つきの光をいくつも重ねたときの和と丸め。
 */
#define SIDE 4
#include "d3d6pix.h"

int _fltused = 0;

static void *lamps[3];
static DWORD forms;
static DWORD seed = 0x3c6ef35u;

static DWORD number(DWORD below) {
    seed = seed * 0x41c64e6du + 0x3039u;
    return (seed >> 16) % below;
}

/* `low` から `high` まで、16 分の 1 刻みの値。 */
static float pick(LONG low, LONG high) {
    return (float)(low + (LONG)number((DWORD)(high - low + 1))) / 16.0f;
}

/* 点を一つ描いて、描かれた画素の色を書く。 */
static void shown(const float *vertex) {
    BYTE *pixels;
    DWORD i;
    HRESULT hr;
    wipe();
    DEVICE(begin_scene)(device);
    hr = DEVICE(draw_primitive)(device, 1, forms, vertex, 1, 0);
    DEVICE(end_scene)(device);
    if (hr != 0) {
        word("draw", (DWORD)hr);
    }
    pixels = open_pixels(target);
    for (i = 0; i < SIDE * SIDE; i++) {
        DWORD color = load(pixels + i / SIDE * got[4] + i % SIDE * 4, 4);
        if (color != EMPTY) {
            put(" ");
            digits(color >> 16 & 0xff);
            digits(color >> 8 & 0xff);
            digits(color & 0xff);
        }
    }
    close_pixels(target);
}

/* 強さ `power` の材料。`plain` なら、拡散は緑、鏡面は赤だけ。 */
static void shining(float power, DWORD plain) {
    DWORD given[20];
    DWORD i;
    for (i = 0; i < 20; i++) {
        given[i] = plain != 0 || i == 0 || i > 16 ? 0 : bits_of(pick(0, i < 13 ? 12 : 3));
    }
    given[0] = 80;
    if (plain != 0) {
        given[2] = bits_of(1.0f);
        given[9] = bits_of(1.0f);
    }
    given[17] = bits_of(power);
    given[19] = 1;
    MATERIAL(material, set_material)(material, given);
}

static HRESULT lamp(void *of, DWORD kind, DWORD size, DWORD plain) {
    DWORD given[20];
    DWORD i;
    given[0] = size;
    given[1] = kind;
    for (i = 2; i < 6; i++) {
        given[i] = bits_of(plain != 0 ? 1.0f : pick(0, 12));
    }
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
    return ON(LIGHT, of, set_light)(of, given);
}

static DWORD color(void) {
    DWORD value = number(256);
    value = value << 8 | number(256);
    return value << 8 | number(256);
}

static void placed(DWORD moved) {
    float matrix[16];
    DWORD i;
    DWORD m;
    for (m = 1; m <= 2; m++) {
        for (i = 0; i < 16; i++) {
            matrix[i] = i % 5 == 0 ? 1.0f : 0.0f;
        }
        for (i = 0; i < 15 && moved != 0; i++) {
            matrix[i] = i % 5 == 0 ? pick(8, 24) : i < 12 && i % 4 != 3 ? pick(-6, 6) : i >= 12 ? pick(-4, 4) : 0.0f;
        }
        if (moved != 0) {
            matrix[2] = matrix[6] = 0.0f;
            matrix[14] = pick(0, 4);
            matrix[10] = 0.5f;
        }
        DEVICE(set_transform)(device, m, matrix);
    }
}

static void vertex(void) {
    float at[8];
    at[0] = pick(-12, 12);
    at[1] = pick(-12, 12);
    at[2] = pick(1, 15);
    at[3] = pick(-12, 12);
    at[4] = pick(-12, 12);
    at[5] = pick(-24, 0);
    at[6] = at[7] = 0.0f;
    shown(at);
}

/* 鏡面の向きと法線の内積を 1024 分の 1 刻みで変える。 */
static void ladder(void) {
    static const float POWERS[7] = {0.0f, 0.0625f, 0.25f, 0.5f, 2.0f, 20.0f, 150.0f};
    DWORD given[20];
    DWORD i;
    DWORD k;
    for (i = 0; i < 20; i++) {
        given[i] = 0;
    }
    given[0] = 80;
    given[1] = 3;
    given[2] = given[3] = given[4] = given[5] = given[11] = bits_of(1.0f);
    given[19] = 1;
    ON(LIGHT, lamps[0], set_light)(lamps[0], given);
    for (k = 0; k < 7; k++) {
        put("power");
        for (i = 1; i <= 40; i++) {
            DWORD step = i <= 16 ? i : i <= 24 ? 1000 + i : i * 24;
            float at[8] = {0.0f, 0.0f, 0.5f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f};
            at[5] = -(float)(LONG)step / 1024.0f;
            shining(POWERS[k], 1);
            shown(at);
        }
        put("\r\n");
    }
}

static void version_of(DWORD version) {
    static const float WIDE[16] = {0.25f, 0, 0, 0, 0, 0.25f, 0, 0, 0, 0, 0.5f, 0, 0, 0, 0, 1.0f};
    DWORD handle = 0;
    DWORD i;
    DWORD k;
    forms = version == 0 ? 1 : 0x112;
    open_version(version, SIDE);
    put(at->name);
    put("\r\n");
    DEVICE(set_render_state)(device, 22, 1);
    DEVICE(set_render_state)(device, 29, 1);
    open_view();
    ROOT(create_material)(root3d, &material, NULL);
    shining(8.0f, 1);
    MATERIAL(material, get_handle)(material, device, &handle);
    DEVICE(set_light_state)(device, 1, handle);
    DEVICE(set_transform)(device, 3, WIDE);
    for (i = 0; i < 3; i++) {
        ROOT(create_light)(root3d, &lamps[i], NULL);
    }
    VIEW(view, add_light)(view, lamps[0]);
    ladder();
    VIEW(view, add_light)(view, lamps[1]);
    VIEW(view, add_light)(view, lamps[2]);
    put("mixed\r\n");
    for (i = 0; i < 60; i++) {
        placed(number(2));
        for (k = 0; k < 3; k++) {
            DWORD kind = 1 + number(3);
            DWORD size = number(2) != 0 ? 76 : 80;
            lamp(lamps[k], kind, size, 0);
        }
        DEVICE(set_light_state)(device, 2, color());
        for (k = 0; k < 4; k++) {
            shining(pick(4, 192), 0);
            vertex();
        }
        put("\r\n");
    }
    VIEW(view, delete_light)(view, lamps[1]);
    VIEW(view, delete_light)(view, lamps[2]);
    DEVICE(set_light_state)(device, 2, 0);
    for (i = 0; i < 80; i++) {
        DWORD kind = 4 + i % 2;
        /* 種類 5 を 76 バイトで置いて描くと Windows が落ちるので、置くのは 80 バイトの形だけ。 */
        DWORD size = kind == 4 && i / 2 % 2 != 0 ? 76 : 80;
        placed(i / 40);
        word("kind", kind);
        word("size", size);
        word("light", (DWORD)lamp(lamps[0], kind, size, 1));
        for (k = 0; k < 4; k++) {
            shining(pick(4, 192), 1);
            vertex();
        }
        put("\r\n");
    }
    VIEW(view, delete_light)(view, lamps[0]);
    for (i = 0; i < 3; i++) {
        word("end", release(lamps[i]));
    }
    word("end", release(view));
    word("end", release(material));
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6glow: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    end_all();
    put("d3d6glow: exit\r\n");
    ExitProcess(42);
}
