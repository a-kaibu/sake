/*
 * 装置の文脈の CreateEffect。ぼかし、算術合成、彩度の出力を DrawImage した画素を見る。
 */
#include "d2ddevice.h"
#include "d2dpaint.h"

#define CONTEXT_DRAW_IMAGE 83

static void *context, *texture, *below, *above;

static void drawn(const char *name, void *image, const float *offset) {
    begin(context);
    clear(context, 0.0f, 0.0f, 0.0f, 0.0f);
    SLOT(CALL5, context, CONTEXT_DRAW_IMAGE)(context, (DWORD)image, (DWORD)offset, 0, 0, 0);
    line(name, end(context));
    texture_rows(name, texture, 16, 16, BGRA);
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

/* 透けと色を画素ごとに変えた絵 (透けを掛けた色)。 */
static void *shaded(const char *name, DWORD width, DWORD height, DWORD seed) {
    static const DWORD properties[4] = {BGRA, PREMULTIPLIED, 0, 0};
    static DWORD pixels[64];
    void *made = NULL;
    DWORD i;
    for (i = 0; i < width * height; i++) {
        DWORD a = (i * 37u + seed * 91u) % 256u, r = (i * 71u + seed * 13u) % (a + 1u), g = (i * 29u + seed * 53u) % (a + 1u), b = (i * 11u + seed * 7u) % (a + 1u);
        pixels[i] = a << 24 | r << 16 | g << 8 | b;
    }
    line(name, SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, width, height, (DWORD)pixels, width * 4u, (DWORD)properties, (DWORD)&made));
    return made;
}

static void arithmetic(void) {
    static const DWORD id[4] = {0xFC151437u, 0x4784049Au, 0xC4F14AA2u, 0x8709F2DAu};
    static const float offset[2] = {2.0f, 1.0f};
    static const float coefficients[][4] = {
        {1.0f, 0.0f, 0.0f, 0.0f}, {0.0f, 1.0f, 0.0f, 0.0f}, {0.0f, 0.0f, 1.0f, 0.0f}, {0.0f, 0.5f, 0.5f, 0.0f}, {0.3f, 0.6f, 0.7f, -0.1f}, {0.0f, 1.0f, -1.0f, 0.25f}, {-1.0f, 1.3f, 1.1f, 0.0f},
    };
    void *made = effect("arithmetic", id), *image;
    DWORD i, clamp = 1;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 1, (DWORD)above, 1);
    image = output(made);
    drawn("arithmetic.default", image, offset);
    for (i = 0; i < sizeof coefficients / sizeof coefficients[0]; i++) {
        set("arithmetic.set", made, 0, coefficients[i], 16);
        drawn("arithmetic", image, offset);
    }
    set("arithmetic.clamp", made, 1, &clamp, 4);
    for (i = 3; i < sizeof coefficients / sizeof coefficients[0]; i++) {
        set("arithmetic.set", made, 0, coefficients[i], 16);
        drawn("arithmetic.clamped", image, offset);
    }
    release_line("arithmetic.image.release", image);
    release_line("arithmetic.release", made);
}

static void saturation(void) {
    static const DWORD id[4] = {0x5CB2D9CFu, 0x459F327Du, 0xC040CEA0u, 0xF76B08B2u};
    static const float offset[2] = {2.0f, 1.0f};
    static const float values[] = {0.0f, 1.0f, 0.25f, 0.8f};
    void *made = effect("saturation", id), *image;
    DWORD i;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("saturation.default", image, offset);
    for (i = 0; i < sizeof values / sizeof values[0]; i++) {
        set("saturation.set", made, 0, &values[i], 4);
        drawn("saturation", image, offset);
    }
    release_line("saturation.image.release", image);
    release_line("saturation.release", made);
}

/* 中の一画素だけが白い絵で核を、色の違う絵で足し方を見る。 */
static void blur(void) {
    static const DWORD id[4] = {0x1FEB6D69u, 0x4AC92FE6u, 0x7F1D588Cu, 0xA5A6E793u};
    static const float offset[2] = {6.0f, 6.0f};
    static const float deviations[] = {0.0f, 0.5f, 1.0f, 2.0f};
    static const DWORD properties[4] = {BGRA, PREMULTIPLIED, 0, 0};
    static const DWORD white = 0xFFFFFFFFu;
    void *made = effect("blur", id), *image, *dot = NULL;
    DWORD i, hard = 1;
    if (made == NULL) return;
    line("dot", SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, 1, 1, (DWORD)&white, 4u, (DWORD)properties, (DWORD)&dot));
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)dot, 1);
    image = output(made);
    drawn("blur.default", image, offset);
    for (i = 0; i < sizeof deviations / sizeof deviations[0]; i++) {
        set("blur.set", made, 0, &deviations[i], 4);
        drawn("blur.dot", image, offset);
    }
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    for (i = 0; i < sizeof deviations / sizeof deviations[0]; i++) {
        set("blur.set", made, 0, &deviations[i], 4);
        drawn("blur", image, offset);
    }
    set("blur.border", made, 2, &hard, 4);
    for (i = 1; i < sizeof deviations / sizeof deviations[0]; i++) {
        set("blur.set", made, 0, &deviations[i], 4);
        drawn("blur.hard", image, offset);
    }
    release_line("blur.image.release", image);
    release_line("blur.release", made);
    release_line("dot.release", dot);
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dfilter");
    texture = texture_new(16, 16, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    below = shaded("below", 4, 4, 1);
    above = shaded("above", 4, 4, 2);
    arithmetic();
    saturation();
    blur();
    release_line("above.release", above);
    release_line("below.release", below);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2dfilter");
    ExitProcess(42);
}
