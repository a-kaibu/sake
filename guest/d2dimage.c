/*
 * 装置の文脈の DrawImage にビットマップを渡した画素。ずらし、元の所、混ぜ方、重ね方、変換、点の数を変える。
 */
#include "d2ddevice.h"

#define CONTEXT_DRAW_IMAGE 83

static void *context, *texture, *picture;

/* 半分透けた下地を塗ってから、一回描いて面の画素を書く。 */
static void drawn(const char *name, void *image, const float *offset, const float *part, DWORD mode, DWORD composite) {
    static const DWORD back[4] = {0x3E800000u, HALF, 0x3F400000u, HALF};
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)back);
    SLOT(CALL5, context, CONTEXT_DRAW_IMAGE)(context, (DWORD)image, (DWORD)offset, (DWORD)part, mode, composite);
    line(name, end(context));
    texture_rows(name, texture, 16, 8, BGRA);
}

static void pictures(void) {
    static const DWORD properties[4] = {BGRA, PREMULTIPLIED, 0, 0};
    static DWORD pixels[16];
    static const float offsets[][2] = {{2.0f, 2.0f}, {1.5f, 1.25f}, {-2.0f, -1.0f}, {14.0f, 6.0f}};
    static const float parts[][4] = {{1.0f, 1.0f, 3.0f, 3.0f}, {0.5f, 0.25f, 3.5f, 2.75f}, {-1.0f, -1.0f, 5.0f, 5.0f}, {3.0f, 3.0f, 1.0f, 1.0f}, {6.0f, 6.0f, 9.0f, 9.0f}};
    static const float turned[6] = {1.5f, 0.0f, 0.0f, 1.25f, 0.5f, 0.75f};
    static const float identity[6] = {1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f};
    DWORD dense[4] = {BGRA, PREMULTIPLIED, DOTS144, DOTS144};
    void *fine = NULL;
    DWORD mode, i;
    for (i = 0; i < 16; i++) {
        DWORD x = i % 4, y = i / 4;
        pixels[i] = 0xFF000000u | (x * 85u) << 16 | (y * 85u) << 8 | ((x ^ y) & 1u) * 255u;
    }
    pixels[5] = 0x80402010u;
    pixels[10] = 0;
    line("bitmap", SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, 4, 4, (DWORD)pixels, 16, (DWORD)properties, (DWORD)&picture));
    line("fine", SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, 4, 4, (DWORD)pixels, 16, (DWORD)dense, (DWORD)&fine));
    for (mode = 0; mode < 2; mode++) {
        line("mode", mode);
        drawn("none", picture, NULL, NULL, mode, 0);
        for (i = 0; i < sizeof offsets / sizeof offsets[0]; i++) {
            drawn("offset", picture, offsets[i], NULL, mode, 0);
        }
        for (i = 0; i < sizeof parts / sizeof parts[0]; i++) {
            drawn("part", picture, offsets[0], parts[i], mode, 0);
        }
        drawn("fine", fine, offsets[0], NULL, mode, 0);
        SLOT(CALL1, context, TARGET_SET_TRANSFORM)(context, (DWORD)turned);
        drawn("scaled", picture, offsets[0], parts[0], mode, 0);
        SLOT(CALL1, context, TARGET_SET_TRANSFORM)(context, (DWORD)identity);
    }
    for (i = 0; i < 14; i++) {
        line("composite", i);
        drawn("composite", picture, offsets[1], NULL, 1, i);
    }
    for (i = 0; i < 13; i++) {
        line("whole", i);
        drawn("whole", picture, offsets[0], NULL, 0, i);
    }
    drawn("whole.part", picture, offsets[0], parts[0], 1, 10);
    drawn("whole.part", picture, offsets[0], parts[0], 1, 11);
    drawn("interpolation", picture, NULL, NULL, 6, 0);
    release_line("fine.release", fine);
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dimage");
    texture = texture_new(16, 8, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    pictures();
    release_line("picture.release", picture);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2dimage");
    ExitProcess(42);
}
