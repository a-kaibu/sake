/*
 * Direct3D 9 の回した四角形の標本 (d3d9)。体験版 e155 (NeXAS) の題名の画面と同じ頂点: 端数のある位置、z=1、FVF 0x1C4 の帯、線形の標本、
 * 面の外へ出る四角形。
 *
 * 隣り合うテクセルが 0 と 255 の絵で混ぜる重みを (青は横、緑は縦)、乱数の絵で画素を測り、面の画素の FNV-1a と間を空けた 8 画素を書く。
 */
#include "d3d9trial.h"

/* 四角形の 4 頂点の (x, y) と、右と下の座標。大きさは絵の一辺。 */
typedef struct {
    float place[8];
    float u, v;
    DWORD side;
} TURNED;

static const TURNED TURNS[8] = {
    {{-73.114586f, -60.868782f, 155.8687f, -58.10251f, -75.88086f, 168.1145f, 153.10242f, 170.88077f}, 0.89453125f, 0.89453125f, 256},
    {{406.46866f, 323.92688f, 390.88535f, 405.45087f, 325.92688f, 308.53134f, 310.3436f, 390.05533f}, 0.6484375f, 0.640625f, 128},
    {{717.57544f, 252.5528f, 715.4472f, 152.57544f, 818.55255f, 250.40327f, 816.4243f, 150.42593f}, 0.78125f, 0.7890625f, 128},
    {{121.339676f, 292.6454f, -8.762291f, 277.33282f, 136.76913f, 161.5503f, 6.667179f, 146.2377f}, 0.51171875f, 0.515625f, 256},
    {{333.00482f, 243.40594f, 515.59406f, 157.0048f, 419.40594f, 425.99518f, 601.9952f, 339.59406f}, 0.7890625f, 0.7890625f, 256},
    {{833.754f, 496.40277f, 750.5972f, 695.754f, 634.4028f, 413.24597f, 551.246f, 612.5972f}, 0.84375f, 0.84375f, 256},
    {{717.79126f, 252.75871f, 817.7587f, 250.20876f, 715.21576f, 151.79156f, 815.1832f, 149.24161f}, 0.78125f, 0.7890625f, 128},
    {{780.9539f, 341.80835f, 855.19165f, 450.95395f, 671.80835f, 416.04605f, 746.0461f, 525.19165f}, 0.515625f, 0.515625f, 256},
};

static void *frame;
static DWORD wide = 800, high = 600;

static void *picture(DWORD side, BOOL ramp) {
    void *made = texture_of(side, side, 0, D3DFMT_A8R8G8B8, MANAGED);
    DWORD pitch, x, y;
    BYTE *bits = lock_level(made, 0, &pitch);
    for (y = 0; y < side; y++) {
        for (x = 0; x < side; x++) {
            *(DWORD *)(bits + y * pitch + 4 * x) = ramp ? 0xFF000000u | (y & 1 ? 0xFF00u : 0u) | (x & 1 ? 0xFFu : 0u) : noise(x, y);
        }
    }
    unlock_level(made);
    return made;
}

static void turn(const char *name, const TURNED *shape, void *texture, DWORD color) {
    VERTEX list[4];
    DWORD i, hr;
    for (i = 0; i < 4; i++) {
        list[i].x = shape->place[2 * i];
        list[i].y = shape->place[2 * i + 1];
        list[i].z = 1;
        list[i].rhw = 1;
        list[i].color = color;
        list[i].specular = 0xFF000000u;
        list[i].u = i & 1u ? shape->u : 0;
        list[i].v = i >> 1 ? shape->v : 0;
    }
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)texture);
    SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0x204060u, 0x3F800000u, 0);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    hr = SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, 5, 2, (DWORD)list, sizeof(VERTEX));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    line(name, hr);
    digest_of(frame, wide, high);
}

/* 測定用: 左上が (left, top) の 64x64 画素の重み。 */
static void window_at(DWORD left, DWORD top) {
    DWORD locked[2];
    DWORD x, y;
    line("window.left", left);
    line("window.top", top);
    SLOT(CALL3, memory, SURFACE9_LOCK_RECT)(memory, (DWORD)locked, 0, 0x10);
    for (y = 0; y < 64; y++) {
        char text[264];
        DWORD n = 0;
        for (x = 0; x < 64; x++) {
            DWORD v = word_at((const BYTE *)locked[1], locked[0], left + x, top + y);
            int k;
            for (k = 12; k >= 0; k -= 4) { text[n++] = "0123456789abcdef"[v >> k & 15]; }
        }
        text[n++] = 13; text[n++] = 10; text[n] = 0;
        put(text);
    }
    SLOT(CALL0, memory, SURFACE9_UNLOCK_RECT)(memory);
}

static DWORD kept_in(float at, DWORD len) {
    if (at < 32) { return 0; }
    return at > (float)(int)(len - 32) ? len - 64 : (DWORD)(int)at - 32;
}

/* 測定用: 少しずらした位置。 */
static void moved(const TURNED *shape, float x, float y, void *ramp, DWORD shown) {
    TURNED at = *shape;
    DWORD i;
    for (i = 0; i < 8; i++) { at.place[i] += i & 1 ? y : x; }
    d3d_words("place", 0, (const DWORD *)at.place, 8);
    turn("weights", &at, ramp, 0xFFFFFFFFu);
    if (shown) {
        window_at(kept_in((at.place[0] + at.place[6]) / 2, wide), kept_in((at.place[1] + at.place[7]) / 2, high));
    }
}

static float kept_x(float at) { return at < 0 ? 0 : at > 800 ? 800 : at; }
static float kept_y(float at) { return at < 0 ? 0 : at > 600 ? 600 : at; }

/* 測定用: 0 から 1 の乱数。 */
static float random(void) {
    static DWORD seed = 20261222;
    seed = seed * 1664525u + 1013904223u;
    return (float)(int)(seed >> 12) / 1048576.0f;
}

/* 測定用: 時計回りの三角形 `at` の、頂点の順だけを変えた (初めの頂点の 3 通りと逆回りの 3 通りの、初めの `count` 個の) 絵。 */
static void every_turn(const char *name, DWORD index, const float *at, void *ramp, DWORD count) {
    static const float COORDS[3][2] = {{0.11f, 0.07f}, {0.83f, 0.21f}, {0.34f, 0.91f}};
    static const BYTE ORDERS[6][3] = {{0, 1, 2}, {1, 2, 0}, {2, 0, 1}, {0, 2, 1}, {2, 1, 0}, {1, 0, 2}};
    DWORD n, k;
    for (n = 0; n < count; n++) {
        VERTEX list[3];
        float x, y;
        for (k = 0; k < 3; k++) {
            DWORD from = ORDERS[n][k];
            list[k].x = at[2 * from]; list[k].y = at[2 * from + 1]; list[k].z = 1; list[k].rhw = 1;
            list[k].color = 0xFFFFFFFFu; list[k].specular = 0xFF000000u;
            list[k].u = COORDS[from][0]; list[k].v = COORDS[from][1];
        }
        line(name, index << 8 | n);
        d3d_words("list", 0, (const DWORD *)list, 24);
        SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)ramp);
        SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0x204060u, 0x3F800000u, 0);
        SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
        k = SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, 4, 1, (DWORD)list, sizeof(VERTEX));
        SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
        line("weights", k);
        digest_of(frame, wide, high);
        x = (kept_x(at[0]) + kept_x(at[2]) + kept_x(at[4])) / 3;
        y = (kept_y(at[1]) + kept_y(at[3]) + kept_y(at[5])) / 3;
        window_at(kept_in(x, wide), kept_in(y, high));
    }
}

/* 測定用: 一度の描画でつながる `faces` 個の三角形 (型 `kind`) と、それぞれの三角形の辺りの絵。 */
static void joined(const char *name, DWORD index, DWORD kind, DWORD count, DWORD faces, void *ramp, float step) {
    VERTEX list[8];
    DWORD k, n;
    float x = random() * 1000 - 100, y = random() * 800 - 100;
    for (k = 0; k < count; k++) {
        list[k].x = x + random() * 400 - 200; list[k].y = y + random() * 400 - 200; list[k].z = 1; list[k].rhw = 1;
        x += random() * 160 - 80; y += random() * 160 - 80;
        if (step > 0) { list[k].x = (float)(int)(list[k].x / step) * step + 0.3f; list[k].y = (float)(int)(list[k].y / step) * step + 0.7f; }
        list[k].color = 0xFFFFFFFFu; list[k].specular = 0xFF000000u;
        list[k].u = random(); list[k].v = random();
    }
    line(name, index);
    for (k = 0; k < count; k++) { d3d_words("vertex", 0, (const DWORD *)&list[k], 8); }
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)ramp);
    SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0x204060u, 0x3F800000u, 0);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    k = SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, kind, faces, (DWORD)list, sizeof(VERTEX));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    line("weights", k);
    digest_of(frame, wide, high);
    for (n = 0; n < faces; n++) {
        DWORD a = kind == 4 ? 3 * n : kind == 6 ? 0 : n, b = kind == 4 ? a + 1 : n + 1;
        window_at(kept_in((kept_x(list[a].x) + kept_x(list[b].x) + kept_x(list[b + 1].x)) / 3, wide),
                  kept_in((kept_y(list[a].y) + kept_y(list[b].y) + kept_y(list[b + 1].y)) / 3, high));
    }
}

static void *surfaces[5];
static void *copies[5];

void entry(void) {
    void *ramps[2];
    void *noises[2];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9turn: start\r\n");
    open_trial();
    line("rendertarget", SLOT(CALL8, dev, DEVICE9_CREATE_RENDER_TARGET)(dev, 800, 600, D3DFMT_X8R8G8B8, 0, 0, 1, (DWORD)&frame, 0));
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)frame);
    ramps[0] = picture(128, 1);
    ramps[1] = picture(256, 1);
    noises[0] = picture(128, 0);
    noises[1] = picture(256, 0);
    SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, TRIAL_FVF);
    render_state(0x16, 1);
    render_state(0x1D, 1);
    render_state(0x13, 5);
    render_state(0x14, 6);
    sampler_state(5, 2);
    sampler_state(6, 2);
    render_state(0x1B, 0);
    for (i = 0; i < 30; i++) { joined("strip", i, 5, 8, 6, ramps[1], 0); }
    for (i = 0; i < 15; i++) { joined("fan", i, 6, 7, 5, ramps[1], 0); }
    for (i = 0; i < 15; i++) { joined("tied", i, 5, 8, 6, ramps[1], 90); }
    render_state(0x16, 3);
    for (i = 0; i < 15; i++) { joined("culled", i, 5, 8, 6, ramps[1], 0); }
    put("d3d9turn: measured\r\n");
    ExitProcess(42);
    for (i = 0; i < 8; i++) {
        line("turn", i);
        render_state(0x1B, 0);
        turn("weights", &TURNS[i], ramps[TURNS[i].side >> 8], 0xFFFFFFFFu);
        render_state(0x1B, 1);
        turn("noise", &TURNS[i], noises[TURNS[i].side >> 8], 0xFFFFFFFFu);
    }
    render_state(0x1B, 0);
    for (i = 0; i < 10; i++) {
        /* 底辺か上の辺が水平な三角形: 向かいの頂点の横の位置。 */
        static const float tips[5] = {-83.3f, 41.7f, 77.9f, 121.4f, 201.6f};
        float base = 291.3f, apex = base + tips[i % 5];
        float flat = i < 5 ? 402.2f : 215.6f, tip = i < 5 ? 215.6f : 402.2f;
        float at[6];
        at[0] = apex; at[1] = tip; at[2] = base + (i < 5 ? 154.3f : 0); at[3] = flat; at[4] = base + (i < 5 ? 0 : 154.3f); at[5] = flat;
        every_turn("flat", i, at, ramps[1], i % 5 == 1 ? 6 : 3);
    }
    for (i = 0; i < 12; i++) {
        /* 二つの頂点が一つの端の外へ出る三角形と、一つだけ出る三角形。 */
        static const float shapes[12][6] = {
            {634.4f, 413.2f, 750.6f, 695.8f, 551.2f, 612.6f}, {612.3f, 398.6f, 640.7f, 655.1f, 480.9f, 702.4f}, {700.3f, 431.1f, 697.3f, 603, 463.6f, 600.7f},
            {400.1f, 171.3f, 310.7f, -48.2f, 520.6f, -23.9f}, {300.4f, 144.8f, 311.9f, -31.6f, 501.2f, -77.3f},
            {101.7f, 233.4f, -41.3f, 311.8f, -66.2f, 144.9f}, {77.1f, 401.2f, -20.8f, 330.3f, -91.4f, 219.6f},
            {702.2f, 288.8f, 841.9f, 177.6f, 866.3f, 351.7f}, {733.7f, 133.9f, 911.2f, 203.8f, 822.1f, 299.4f},
            {-51.6f, 299.7f, 160.8f, 211.3f, 120.4f, 388.1f}, {-51.6f, -40.2f, 160.8f, 71.3f, 44.4f, 188.1f}, {851.2f, 644.9f, 611.3f, 533.7f, 720.8f, 402.6f}};
        every_turn("cut", i, shapes[i], ramps[1], 6);
    }
    for (i = 0; i < 40; i++) {
        float at[6];
        DWORD k;
        for (k = 0; k < 6; k++) { at[k] = k & 1 ? random() * 900 - 150 : random() * 1100 - 150; }
        every_turn("random", i, at, ramps[1], 1);
    }
    for (i = 0; i < 5; i++) {
        static const WORD sizes[5][2] = {{640, 480}, {1024, 768}, {1280, 720}, {256, 256}, {801, 601}};
        float x, y;
        wide = sizes[i][0];
        high = sizes[i][1];
        x = (float)(int)wide - 800;
        y = (float)(int)high - 600;
        line("wide", wide);
        SLOT(CALL8, dev, DEVICE9_CREATE_RENDER_TARGET)(dev, wide, high, D3DFMT_X8R8G8B8, 0, 0, 1, (DWORD)&surfaces[i], 0);
        SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, wide, high, D3DFMT_X8R8G8B8, SYSTEMMEM, (DWORD)&copies[i], 0);
        SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)surfaces[i]);
        frame = surfaces[i];
        memory = copies[i];
        moved(&TURNS[0], 0, 0, ramps[1], 0);
        moved(&TURNS[1], x / 2, y / 2, ramps[0], 0);
        moved(&TURNS[5], x, y, ramps[1], 0);
        moved(&TURNS[6], x, 40 - TURNS[6].place[7], ramps[0], 0);
        moved(&TURNS[7], x, y, ramps[1], 0);
    }
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, 0);
    ExitProcess(42);
    for (i = 0; i < 2; i++) {
        d3d_release("ramp", ramps[i]);
        d3d_release("noise", noises[i]);
    }
    d3d_release("frame", frame);
    d3d_release("memory", memory);
    d3d_release("dev", dev);
    d3d_release("d3d", d3d);
    put("d3d9turn: end\r\n");
    ExitProcess(42);
}
