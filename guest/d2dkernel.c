/*
 * 装置の文脈の CreateEffect。膨張と収縮 (Morphology)、畳み込み (ConvolveMatrix) のエフェクトの出力を DrawImage した画素を見る。
 */
#include "d2ddevice.h"
#include "d2dpaint.h"

#define CONTEXT_DRAW_IMAGE 83

static void *context, *texture, *below;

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

static void morphology(void) {
    static const DWORD id[4] = {0xEAE6C40Du, 0x4C2D626Au, 0x1039CBBFu, 0x02E2AB01u};
    static const float offset[2] = {2.0f, 2.0f};
    static const DWORD sizes[][3] = {{0, 1, 1}, {0, 3, 1}, {0, 1, 3}, {0, 3, 3}, {0, 2, 2}, {1, 3, 1}, {1, 1, 3}, {1, 3, 3}, {1, 2, 2}, {1, 5, 5}};
    void *made = effect("morphology", id), *image;
    DWORD i;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("morphology.default", image, offset);
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        set("morphology.mode", made, 0, &sizes[i][0], 4);
        set("morphology.width", made, 1, &sizes[i][1], 4);
        set("morphology.height", made, 2, &sizes[i][2], 4);
        drawn("morphology", image, offset);
    }
    release_line("morphology.image.release", image);
    release_line("morphology.release", made);
}

static void convolve(void) {
    static const DWORD id[4] = {0x407F8C08u, 0x43315533u, 0xCC2341A3u, 0x3E847738u};
    static const float offset[2] = {2.0f, 2.0f};
    static const float same[9] = {0.0f, 0.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f, 0.0f, 0.0f};
    static const float right[9] = {0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f, 0.0f};
    static const float below_of[9] = {0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 1.0f, 0.0f};
    static const float blur[9] = {1.0f, 2.0f, 1.0f, 2.0f, 4.0f, 2.0f, 1.0f, 2.0f, 1.0f};
    static const float sharpen[9] = {0.0f, -1.0f, 0.0f, -1.0f, 5.0f, -1.0f, 0.0f, -1.0f, 0.0f};
    static const float divisor = 16.0f, one = 1.0f, bias = 0.25f;
    static const DWORD yes = 1, hard = 1;
    void *made = effect("convolve", id), *image;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("convolve.default", image, offset);
    set("convolve.kernel", made, 4, same, sizeof same);
    drawn("convolve", image, offset);
    set("convolve.kernel", made, 4, right, sizeof right);
    drawn("convolve", image, offset);
    set("convolve.kernel", made, 4, below_of, sizeof below_of);
    drawn("convolve", image, offset);
    set("convolve.kernel", made, 4, blur, sizeof blur);
    set("convolve.divisor", made, 5, &divisor, 4);
    drawn("convolve", image, offset);
    set("convolve.border", made, 9, &hard, 4);
    drawn("convolve", image, offset);
    set("convolve.kernel", made, 4, sharpen, sizeof sharpen);
    set("convolve.divisor", made, 5, &one, 4);
    drawn("convolve", image, offset);
    set("convolve.preserve", made, 8, &yes, 4);
    drawn("convolve", image, offset);
    set("convolve.bias", made, 6, &bias, 4);
    drawn("convolve", image, offset);
    release_line("convolve.image.release", image);
    release_line("convolve.release", made);
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dkernel");
    texture = texture_new(8, 8, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    below = shaded("below", 4, 4, 1);
    morphology();
    convolve();
    release_line("below.release", below);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2dkernel");
    ExitProcess(42);
}
