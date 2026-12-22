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

/* 測定用: 四角形の中央の 64x64 画素の重み。 */
static void window_of(const TURNED *shape) {
    DWORD locked[2];
    DWORD x, y, left, top;
    float cx = (shape->place[0] + shape->place[6]) / 2, cy = (shape->place[1] + shape->place[7]) / 2;
    left = cx < 32 ? 0 : (DWORD)(int)cx - 32;
    top = cy < 32 ? 0 : (DWORD)(int)cy - 32;
    if (left > wide - 64) { left = wide - 64; }
    if (top > high - 64) { top = high - 64; }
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

/* 測定用: 描く先の大きさと、少しずつずらした位置。 */
static void moved(const TURNED *shape, float x, float y, void *ramp) {
    TURNED at = *shape;
    DWORD i;
    for (i = 0; i < 8; i++) { at.place[i] += i & 1 ? y : x; }
    d3d_words("place", 0, (const DWORD *)at.place, 8);
    turn("weights", &at, ramp, 0xFFFFFFFFu);
    window_of(&at);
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
    for (i = 0; i < 8; i++) {
        line("turn", i);
        render_state(0x1B, 0);
        turn("weights", &TURNS[i], ramps[TURNS[i].side >> 8], 0xFFFFFFFFu);
        window_of(&TURNS[i]);
        render_state(0x1B, 1);
        turn("noise", &TURNS[i], noises[TURNS[i].side >> 8], 0xFFFFFFFFu);
    }
    render_state(0x1B, 0);
    for (i = 1; i < 7; i++) {
        moved(&TURNS[5], 3.37f * (float)(int)i, -1.71f * (float)(int)i, ramps[1]);
        moved(&TURNS[7], -2.63f * (float)(int)i, 5.19f * (float)(int)i, ramps[1]);
    }
    for (i = 0; i < 12; i++) {
        /* 傾き (右の辺の上下のずれ) と、右・下・左へはみ出す長さ。 */
        static const float rests[12][4] = {{0, 0.5f, 0, 0}, {0, 1, 0, 0}, {0, 5, 0, 0}, {0, 30, 0, 0}, {0, 0, 0.5f, 0}, {0, 0, 7.3f, 0},
                                           {0, 0, 0, 0.5f}, {0, 0, 0, 40}, {3, 0.5f, 0, 0}, {3, 2, 0, 0}, {3, 0, 0.5f, 0}, {3, 40, 0, 0}};
        const float *rest = rests[i];
        float right = rest[1] == 0 ? 700.3f : 799.5f + rest[1], low = rest[2] == 0 ? 520.6f : 599.5f + rest[2];
        float left = rest[3] == 0 ? right - 233.7f : -0.5f - rest[3], up = low - 171.9f;
        TURNED at = {{0}, 0.7890625f, 0.640625f, 256};
        at.place[0] = left; at.place[1] = up;
        at.place[2] = rest[3] == 0 ? right : left + 233.7f; at.place[3] = up + rest[0];
        at.place[4] = left - rest[0]; at.place[5] = low;
        at.place[6] = at.place[2] - rest[0]; at.place[7] = low + rest[0];
        moved(&at, 0, 0, ramps[1]);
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
        moved(&TURNS[0], 0, 0, ramps[1]);
        moved(&TURNS[1], x / 2, y / 2, ramps[0]);
        moved(&TURNS[5], x, y, ramps[1]);
        moved(&TURNS[6], x, 40 - TURNS[6].place[7], ramps[0]);
        moved(&TURNS[7], x, y, ramps[1]);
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
