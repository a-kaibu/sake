/*
 * 装置の文脈の DrawBitmap と DrawImage の補間の方式 2 から 5 を、ビットマップの画素が描画先の画素にちょうど重なる置き方で描いた画素。
 * 同じ置き方の最も近い画素 (0) と線形 (1) も描いて比べる。
 */
#include "d2ddevice.h"

#define CONTEXT_DRAW_IMAGE 83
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

static void image(const char *name, const float *offset, const float *part, DWORD mode, DWORD composite) {
    static const DWORD back[4] = {0x3E800000u, HALF, 0x3F400000u, HALF};
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)back);
    SLOT(CALL5, context, CONTEXT_DRAW_IMAGE)(context, (DWORD)picture, (DWORD)offset, (DWORD)part, mode, composite);
    line(name, end(context));
    texture_rows(name, texture, 16, 8, BGRA);
}

static void pictures(void) {
    static const DWORD properties[4] = {BGRA, PREMULTIPLIED, 0, 0};
    static DWORD pixels[16];
    static const float places[][4] = {{2.0f, 2.0f, 6.0f, 6.0f}, {0.0f, 0.0f, 4.0f, 4.0f}, {14.0f, 6.0f, 18.0f, 10.0f}};
    static const float inside[4] = {1.0f, 1.0f, 3.0f, 3.0f};
    static const float small[4] = {5.0f, 3.0f, 7.0f, 5.0f};
    static const float offsets[][2] = {{2.0f, 2.0f}, {-2.0f, -1.0f}};
    static const float shifted[6] = {1.0f, 0.0f, 0.0f, 1.0f, 3.0f, 1.0f};
    static const float identity[6] = {1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f};
    DWORD mode, i;
    for (i = 0; i < 16; i++) {
        DWORD x = i % 4, y = i / 4;
        pixels[i] = 0xFF000000u | (x * 85u) << 16 | (y * 85u) << 8 | ((x ^ y) & 1u) * 255u;
    }
    pixels[5] = 0x80402010u;
    pixels[10] = 0;
    pixels[6] = 0x07070301u;
    line("bitmap", SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, 4, 4, (DWORD)pixels, 16, (DWORD)properties, (DWORD)&picture));
    /* 多点の線形 (3) はちょうど重なる置き方でも画素が違い、立方 (2) は濃さが 1 より薄いと違うので描かない。 */
    for (mode = 0; mode < 6; mode++) {
        if (mode == 3) {
            continue;
        }
        line("mode", mode);
        for (i = 0; i < sizeof places / sizeof places[0]; i++) {
            drawn("place", places[i], 1.0f, mode, NULL);
        }
        drawn("part", small, 1.0f, mode, inside);
        if (mode != 2) {
            drawn("half", places[0], 0.5f, mode, NULL);
            drawn("third", places[0], 0.3f, mode, NULL);
        }
        SLOT(CALL1, context, TARGET_SET_TRANSFORM)(context, (DWORD)shifted);
        drawn("shifted", places[0], 1.0f, mode, NULL);
        SLOT(CALL1, context, TARGET_SET_TRANSFORM)(context, (DWORD)identity);
        for (i = 0; i < sizeof offsets / sizeof offsets[0]; i++) {
            image("image", offsets[i], NULL, mode, 0);
        }
        image("image.part", offsets[0], inside, mode, 0);
        image("image.copy", offsets[0], NULL, mode, 10);
        image("image.xor", offsets[0], NULL, mode, 8);
    }
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dinterp");
    texture = texture_new(16, 8, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    pictures();
    release_line("picture.release", picture);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2dinterp");
    ExitProcess(42);
}
