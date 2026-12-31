/*
 * 装置の文脈の CreateEffect。一つの入力の色を変えるエフェクトと Blend の出力を DrawImage した画素を見る。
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
    texture_rows(name, texture, 8, 8, BGRA);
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

static void opacity(void) {
    static const DWORD id[4] = {0x811D79A4u, 0x4454DE28u, 0x46C69480u, 0x4CBDF885u};
    static const float offset[2] = {2.0f, 1.0f};
    void *made = effect("opacity", id), *image;
    static const float values[] = {0.0f, 1.0f, 0.5f, 0.3f};
    DWORD i;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("opacity.default", image, offset);
    for (i = 0; i < sizeof values / sizeof values[0]; i++) {
        set("opacity.set", made, 0, &values[i], 4);
        drawn("opacity", image, offset);
    }
    release_line("opacity.image.release", image);
    release_line("opacity.release", made);
}

static void invert(void) {
    static const DWORD id[4] = {0xE0C3784Du, 0x4E84CB39u, 0x726BFDB6u, 0x630281F0u};
    static const float offset[2] = {2.0f, 1.0f};
    void *made = effect("invert", id), *image;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("invert.default", image, offset);
    release_line("invert.image.release", image);
    release_line("invert.release", made);
}

static void grayscale(void) {
    static const DWORD id[4] = {0x36DDE0EBu, 0x42E03725u, 0xFB526D83u, 0x44E6AE20u};
    static const float offset[2] = {2.0f, 1.0f};
    void *made = effect("grayscale", id), *image;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("grayscale.default", image, offset);
    release_line("grayscale.image.release", image);
    release_line("grayscale.release", made);
}

static void hue(void) {
    static const DWORD id[4] = {0x0F4458ECu, 0x491B4B32u, 0x73BD859Eu, 0xB63E4DF4u};
    static const float offset[2] = {2.0f, 1.0f};
    void *made = effect("hue", id), *image;
    static const float values[] = {90.0f, 180.0f, 33.0f};
    DWORD i;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("hue.default", image, offset);
    for (i = 0; i < sizeof values / sizeof values[0]; i++) {
        set("hue.set", made, 0, &values[i], 4);
        drawn("hue", image, offset);
    }
    release_line("hue.image.release", image);
    release_line("hue.release", made);
}

static void blend(void) {
    static const DWORD id[4] = {0x81C5B77Bu, 0x4CDD13F8u, 0x90C820ADu, 0x5DC67A54u};
    static const float offset[2] = {2.0f, 1.0f};
    void *made = effect("blend", id), *image;
    DWORD mode;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 1, (DWORD)above, 1);
    image = output(made);
    drawn("blend.default", image, offset);
    for (mode = 0; mode < 26; mode++) {
        /* 4 (DISSOLVE) は画素が乱数で決まる。 */
        if (mode == 4) continue;
        set("blend.set", made, 0, &mode, 4);
        drawn("blend", image, offset);
    }
    release_line("blend.image.release", image);
    release_line("blend.release", made);
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dtone");
    texture = texture_new(8, 8, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    below = shaded("below", 4, 4, 1);
    above = shaded("above", 4, 4, 2);
    opacity();
    invert();
    grayscale();
    hue();
    blend();
    release_line("above.release", above);
    release_line("below.release", below);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2dtone");
    ExitProcess(42);
}
