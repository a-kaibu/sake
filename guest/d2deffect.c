/*
 * 装置の文脈の CreateEffect。Flood と ColorMatrix の出力を DrawImage した画素と、方法の答えを見る。
 */
#include "d2ddevice.h"
#include "d2dpaint.h"

#define CONTEXT_DRAW_IMAGE 83
#define EFFECT_SET_VALUE 9
#define EFFECT_SET_INPUT 14
#define EFFECT_GET_OUTPUT 18

static void *context, *texture, *shades;

static void drawn(const char *name, void *image, const float *offset) {
    begin(context);
    clear(context, 0.25f, 0.5f, 0.75f, 1.0f);
    SLOT(CALL5, context, CONTEXT_DRAW_IMAGE)(context, (DWORD)image, (DWORD)offset, 0, 0, 0);
    line(name, end(context));
    texture_rows(name, texture, 8, 6, BGRA);
}

static void *effect(const char *name, const DWORD *clsid) {
    void *made = UNTOUCHED;
    line(name, SLOT(CALL2, context, CONTEXT_CREATE_EFFECT)(context, (DWORD)clsid, (DWORD)&made));
    return kind_of(made) == 1 ? made : NULL;
}

static void *output(void *from) {
    void *image = NULL;
    SLOT(CALL1, from, EFFECT_GET_OUTPUT)(from, (DWORD)&image);
    return image;
}

static void set(const char *name, void *to, DWORD index, const void *data, DWORD size) {
    line(name, SLOT(CALL4, to, EFFECT_SET_VALUE)(to, index, 0, (DWORD)data, size));
}

static void measure(void) {
    static const DWORD flood_id[4] = {0x61C23C20u, 0x4D8EAE69u, 0x0750CF94u, 0xF238F68Du};
    static const DWORD matrix_id[4] = {0x921F03D6u, 0x47DF641Cu, 0xBBB42D85u, 0x11AE5361u};
    static const DWORD properties[4] = {BGRA, PREMULTIPLIED, 0, 0};
    static const float offset[2] = {2.0f, 1.0f};
    static const float floods[][4] = {{1.0f, 0.0f, 0.0f, 1.0f}, {0.2f, 0.4f, 0.6f, 0.5f}, {1.5f, -0.5f, 0.3f, 0.7f}, {0.0f, 0.0f, 0.0f, 0.0f}};
    static const float matrices[][20] = {
        {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0},
        {0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0},
        {0.5f, 0, 0, 0, 0, 0.5f, 0, 0, 0, 0, 0.5f, 0, 0, 0, 0, 1, 0, 0, 0, 0},
        {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0.5f, 0, 0, 0, 0},
        {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0.1f, 0.2f, 0.3f, 0},
        {0.3f, 0.3f, 0.3f, 0, 0.6f, 0.6f, 0.6f, 0, 0.1f, 0.1f, 0.1f, 0, 0, 0, 0, 1, 0, 0, 0, 0},
    };
    static DWORD pixels[16];
    DWORD i;
    void *flood, *colored, *image;
    for (i = 0; i < 16; i++) {
        /* 透けと色を画素ごとに変える (透けを掛けた色)。 */
        DWORD alpha = i * 17u, x = i % 4, y = i / 4;
        pixels[i] = alpha << 24 | (x * alpha / 3u) << 16 | (y * alpha / 3u) << 8 | ((x ^ y) & 1u) * alpha;
    }
    line("shades", SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, 4, 4, (DWORD)pixels, 16, (DWORD)properties, (DWORD)&shades));
    flood = effect("flood", flood_id);
    if (flood != NULL) {
        image = output(flood);
        drawn("flood.default", image, NULL);
        for (i = 0; i < sizeof floods / sizeof floods[0]; i++) {
            set("flood.set", flood, 0, floods[i], 16);
            drawn("flood", image, NULL);
        }
        drawn("flood.shifted", image, offset);
        release_line("flood.image.release", image);
        release_line("flood.release", flood);
    }
    colored = effect("matrix", matrix_id);
    if (colored != NULL) {
        SLOT(CALL3, colored, EFFECT_SET_INPUT)(colored, 0, (DWORD)shades, 1);
        image = output(colored);
        drawn("matrix.default", image, NULL);
        for (i = 0; i < sizeof matrices / sizeof matrices[0]; i++) {
            set("matrix.set", colored, 0, matrices[i], 80);
            drawn("matrix", image, NULL);
        }
        drawn("matrix.shifted", image, offset);
        release_line("matrix.image.release", image);
        release_line("matrix.release", colored);
    }
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2deffect");
    texture = texture_new(8, 6, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    measure();
    release_line("shades.release", shades);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2deffect");
    ExitProcess(42);
}
