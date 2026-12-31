/*
 * 装置の文脈の CreateEffect。Flood と ColorMatrix の出力を DrawImage した画素と、方法の答えを見る。
 */
#include "d2ddevice.h"
#include "d2dpaint.h"

#define CONTEXT_DRAW_IMAGE 83
#define EFFECT_SET_VALUE 9
#define EFFECT_SET_INPUT 14
#define EFFECT_GET_OUTPUT 18

static void *context, *texture, *shades, *many;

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

/* 透けと色を広く変えた 16x16 の絵に、割り切れない行列を掛けて、透けた黒の上に置く (重ねの丸めを挟まない出力そのもの)。 */
static void drawn_wide(const char *name, void *image) {
    begin(context);
    clear(context, 0.0f, 0.0f, 0.0f, 0.0f);
    SLOT(CALL5, context, CONTEXT_DRAW_IMAGE)(context, (DWORD)image, 0, 0, 0, 0);
    line(name, end(context));
    texture_rows(name, many, 16, 16, BGRA);
}

static void broad(void) {
    static const DWORD properties[4] = {BGRA, PREMULTIPLIED, 0, 0};
    static const DWORD matrix_id[4] = {0x921F03D6u, 0x47DF641Cu, 0xBBB42D85u, 0x11AE5361u};
    static const float matrices[][20] = {
        {0.299f, 0.587f, 0.114f, 0, 0.587f, 0.114f, 0.299f, 0, 0.114f, 0.299f, 0.587f, 0, 0, 0, 0, 1, 0, 0, 0, 0},
        {1.7f, 0, 0, 0, 0, 0.7f, 0, 0, 0, 0, 1.3f, 0, 0, 0, 0, 0.77f, -0.1f, 0.05f, -0.2f, 0},
        {0.6f, 0.1f, 0.2f, 0.4f, 0.3f, 0.6f, 0.1f, 0.3f, 0.1f, 0.3f, 0.6f, 0.2f, 0, 0, 0, 0.3f, 0.25f, 0.35f, 0.45f, 0.05f},
    };
    static DWORD pixels[256];
    void *source = NULL, *colored, *image, *surface, *target, *mine;
    DWORD i;
    for (i = 0; i < 256; i++) {
        DWORD a = i, r = (i * 7u + 3u) % (a + 1u), g = (i * 13u + 5u) % (a + 1u), b = (i * 29u + 11u) % (a + 1u);
        pixels[i] = a << 24 | r << 16 | g << 8 | b;
    }
    many = texture_new(16, 16, BGRA, 0, 0x28, 0);
    surface = surface_of(many);
    line("many.context", D2D1CreateDeviceContext(surface, NULL, &target));
    mine = context;
    context = target;
    line("source", SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, 16, 16, (DWORD)pixels, 64, (DWORD)properties, (DWORD)&source));
    colored = effect("matrix", matrix_id);
    if (colored != NULL) {
        SLOT(CALL3, colored, EFFECT_SET_INPUT)(colored, 0, (DWORD)source, 1);
        image = output(colored);
        line("image.is.effect", (DWORD)(image == colored));
        line("effect.refs", references(colored));
        drawn_wide("wide.identity", image);
        for (i = 0; i < sizeof matrices / sizeof matrices[0]; i++) {
            set("wide.set", colored, 0, matrices[i], 80);
            drawn_wide("wide", image);
        }
        release_line("wide.image.release", image);
        release_line("wide.release", colored);
    }
    context = mine;
    SLOT(CALL0, target, D3D9_RELEASE)(target);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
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
    broad();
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
    SLOT(CALL0, many, D3D9_RELEASE)(many);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2deffect");
    ExitProcess(42);
}
