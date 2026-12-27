/*
 * 装置の文脈の DrawBitmap (D2D1_INTERPOLATION_MODE を受ける 1.1 の方) の画素。混ぜ方の最も近い画素 (0) と線形 (1) の、置く所、元の所、濃さ、変換を変える。
 */
#include "d2ddevice.h"

#define CONTEXT_DRAW_BITMAP1 85

static void *context, *texture, *picture;

static DWORD as_bits(float value) {
    union {
        float value;
        DWORD bits;
    } got;
    got.value = value;
    return got.bits;
}

/* 下地を塗ってから、一回描いて面の画素を書く。 */
static void drawn(const char *name, const float *place, float opacity, DWORD mode, const float *source) {
    static const DWORD back[4] = {0x3E800000u, HALF, 0x3F400000u, ONE};
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)back);
    SLOT(CALL6, context, CONTEXT_DRAW_BITMAP1)(context, (DWORD)picture, (DWORD)place, as_bits(opacity), mode, (DWORD)source, 0);
    line(name, end(context));
    texture_rows(name, texture, 16, 8, BGRA);
}

static void pictures(void) {
    static const DWORD properties[4] = {BGRA, PREMULTIPLIED, 0, 0};
    static DWORD pixels[16];
    static const float places[][4] = {{2.0f, 2.0f, 6.0f, 6.0f}, {1.0f, 1.0f, 13.0f, 7.0f}, {1.5f, 1.25f, 9.75f, 6.5f}, {1.0f, 1.0f, 3.0f, 3.0f}, {13.0f, 7.0f, 1.0f, 1.0f}};
    static const float parts[][4] = {{1.0f, 1.0f, 3.0f, 3.0f}, {0.5f, 0.25f, 3.5f, 2.75f}, {-1.0f, -1.0f, 5.0f, 5.0f}};
    static const float turned[6] = {1.5f, 0.0f, 0.0f, 1.25f, 0.5f, 0.75f};
    static const float identity[6] = {1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f};
    static const float rotated[6] = {0.8f, 0.6f, -0.6f, 0.8f, 6.0f, 0.0f};
    DWORD mode, i;
    for (i = 0; i < 16; i++) {
        DWORD x = i % 4, y = i / 4;
        pixels[i] = 0xFF000000u | (x * 85u) << 16 | (y * 85u) << 8 | ((x ^ y) & 1u) * 255u;
    }
    pixels[5] = 0x80402010u;
    pixels[10] = 0;
    line("bitmap", SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, 4, 4, (DWORD)pixels, 16, (DWORD)properties, (DWORD)&picture));
    for (mode = 0; mode < 2; mode++) {
        line("mode", mode);
        drawn("none", NULL, 1.0f, mode, NULL);
        for (i = 0; i < sizeof places / sizeof places[0]; i++) {
            drawn("place", places[i], 1.0f, mode, NULL);
        }
        for (i = 0; i < sizeof parts / sizeof parts[0]; i++) {
            drawn("part", places[1], 1.0f, mode, parts[i]);
        }
        drawn("half", places[1], 0.5f, mode, NULL);
        SLOT(CALL1, context, TARGET_SET_TRANSFORM)(context, (DWORD)turned);
        drawn("scaled", places[0], 1.0f, mode, NULL);
        if (mode == 0) {
            SLOT(CALL1, context, TARGET_SET_TRANSFORM)(context, (DWORD)rotated);
            drawn("rotated", places[0], 1.0f, mode, NULL);
        }
        SLOT(CALL1, context, TARGET_SET_TRANSFORM)(context, (DWORD)identity);
    }
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dbitmap1");
    texture = texture_new(16, 8, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    pictures();
    release_line("picture.release", picture);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2dbitmap1");
    ExitProcess(42);
}
