/*
 * 装置の文脈の DrawImage の重ね方 BOUNDED_SOURCE_COPY (11) と MASK_INVERT (12) の画素。下地の色と透け、絵のずらし、元の所、混ぜ方を変える。
 */
#include "d2ddevice.h"

#define CONTEXT_DRAW_IMAGE 83

static void *context, *texture, *picture, *shades;

/* 半分透けた下地を塗ってから、一回描いて面の画素を書く。 */
static const DWORD *back;

static void drawn(const char *name, void *image, const float *offset, const float *part, DWORD mode, DWORD composite) {
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)back);
    SLOT(CALL5, context, CONTEXT_DRAW_IMAGE)(context, (DWORD)image, (DWORD)offset, (DWORD)part, mode, composite);
    line(name, end(context));
    texture_rows(name, texture, 16, 8, BGRA);
}

static void pictures(void) {
    static const DWORD properties[4] = {BGRA, PREMULTIPLIED, 0, 0};
    static DWORD pixels[16];
    static const float offsets[][2] = {{2.0f, 2.0f}, {-2.0f, -1.0f}, {14.0f, 6.0f}};
    static const float parts[][4] = {{1.0f, 1.0f, 3.0f, 3.0f}, {-1.0f, -1.0f, 5.0f, 5.0f}, {3.0f, 3.0f, 1.0f, 1.0f}, {6.0f, 6.0f, 9.0f, 9.0f}};
    static const DWORD backs[][4] = {{0x3E800000u, HALF, 0x3F400000u, HALF}, {0x3F000000u, 0x3E4CCCCDu, 0x3F666666u, 0x3F800000u}, {0, 0, 0, 0}};
    DWORD mode, i, composite;
    for (i = 0; i < 16; i++) {
        DWORD x = i % 4, y = i / 4;
        pixels[i] = 0xFF000000u | (x * 85u) << 16 | (y * 85u) << 8 | ((x ^ y) & 1u) * 255u;
    }
    pixels[5] = 0x80402010u;
    pixels[10] = 0;
    line("bitmap", SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, 4, 4, (DWORD)pixels, 16, (DWORD)properties, (DWORD)&picture));
    for (i = 0; i < 16; i++) {
        /* 透けと色を画素ごとに変える (透けを掛けた色)。 */
        DWORD alpha = i * 17u, x = i % 4, y = i / 4;
        pixels[i] = alpha << 24 | (x * alpha / 3u) << 16 | (y * alpha / 3u) << 8 | ((x ^ y) & 1u) * alpha;
    }
    line("shades", SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, 4, 4, (DWORD)pixels, 16, (DWORD)properties, (DWORD)&shades));
    for (i = 0; i < sizeof backs / sizeof backs[0]; i++) {
        back = backs[i];
        for (composite = 11; composite < 13; composite++) {
            line("composite", composite);
            for (mode = 0; mode < 2; mode++) {
                drawn("whole", picture, offsets[0], NULL, mode, composite);
                drawn("shades", shades, offsets[0], NULL, mode, composite);
                drawn("shifted", shades, offsets[1], NULL, mode, composite);
                drawn("part", shades, offsets[0], parts[0], mode, composite);
                drawn("wider", shades, offsets[0], parts[1], mode, composite);
                drawn("outside", shades, offsets[2], parts[3], mode, composite);
            }
        }
    }
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dcomposite");
    texture = texture_new(16, 8, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    pictures();
    release_line("picture.release", picture);
    release_line("shades.release", shades);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2dcomposite");
    ExitProcess(42);
}
