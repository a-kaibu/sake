/*
 * 装置の文脈の CreateEffect。明るさ、変換表、透けの掛け外しのエフェクトの出力を DrawImage した画素を見る。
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

static void brightness(void) {
    static const DWORD id[4] = {0x8CEA8D1Eu, 0x498677B0u, 0x0C2FB9B3u, 0x8778AE0Eu};
    static const float offset[2] = {2.0f, 1.0f};
    void *made = effect("brightness", id), *image;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("brightness.default", image, offset);
    {
        static const float value[] = {0.8f, 0.9f};
        set("brightness.set", made, 0, value, sizeof value);
        drawn("brightness", image, offset);
    }
    {
        static const float value[] = {0.2f, 0.1f};
        set("brightness.set", made, 1, value, sizeof value);
        drawn("brightness", image, offset);
    }
    {
        static const float value[] = {1.0f, 1.0f};
        set("brightness.set", made, 0, value, sizeof value);
        drawn("brightness", image, offset);
    }
    {
        static const float value[] = {0.0f, 0.3f};
        set("brightness.set", made, 1, value, sizeof value);
        drawn("brightness", image, offset);
    }
    {
        static const float value[] = {0.25f, 0.0f};
        set("brightness.set", made, 1, value, sizeof value);
        drawn("brightness", image, offset);
    }
    release_line("brightness.image.release", image);
    release_line("brightness.release", made);
}

static void linear(void) {
    static const DWORD id[4] = {0xAD47C8FDu, 0x4ACC63EFu, 0x9767519Bu, 0x066C039Cu};
    static const float offset[2] = {2.0f, 1.0f};
    void *made = effect("linear", id), *image;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("linear.default", image, offset);
    {
        static const float value[] = {0.25f};
        set("linear.set", made, 0, value, sizeof value);
        drawn("linear", image, offset);
    }
    {
        static const float value[] = {0.5f};
        set("linear.set", made, 1, value, sizeof value);
        drawn("linear", image, offset);
    }
    {
        static const float value[] = {0.75f};
        set("linear.set", made, 3, value, sizeof value);
        drawn("linear", image, offset);
    }
    {
        static const float value[] = {-0.5f};
        set("linear.set", made, 4, value, sizeof value);
        drawn("linear", image, offset);
    }
    {
        static const float value[] = {2.0f};
        set("linear.set", made, 7, value, sizeof value);
        drawn("linear", image, offset);
    }
    {
        static const float value[] = {0.3f};
        set("linear.set", made, 9, value, sizeof value);
        drawn("linear", image, offset);
    }
    {
        static const float value[] = {0.6f};
        set("linear.set", made, 10, value, sizeof value);
        drawn("linear", image, offset);
    }
    {
        static const DWORD value[] = {1};
        set("linear.set", made, 2, value, sizeof value);
        drawn("linear", image, offset);
    }
    release_line("linear.image.release", image);
    release_line("linear.release", made);
}

static void gamma(void) {
    static const DWORD id[4] = {0x409444C4u, 0x41A0C419u, 0xD08CC1B0u, 0x428EA1C0u};
    static const float offset[2] = {2.0f, 1.0f};
    void *made = effect("gamma", id), *image;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("gamma.default", image, offset);
    {
        static const float value[] = {2.0f};
        set("gamma.set", made, 1, value, sizeof value);
        drawn("gamma", image, offset);
    }
    {
        static const float value[] = {0.75f};
        set("gamma.set", made, 0, value, sizeof value);
        drawn("gamma", image, offset);
    }
    {
        static const float value[] = {0.1f};
        set("gamma.set", made, 2, value, sizeof value);
        drawn("gamma", image, offset);
    }
    {
        static const float value[] = {0.5f};
        set("gamma.set", made, 5, value, sizeof value);
        drawn("gamma", image, offset);
    }
    {
        static const float value[] = {2.0f};
        set("gamma.set", made, 13, value, sizeof value);
        drawn("gamma", image, offset);
    }
    release_line("gamma.image.release", image);
    release_line("gamma.release", made);
}

static void table(void) {
    static const DWORD id[4] = {0x5BF818C3u, 0x48CB5E43u, 0x838631B6u, 0xD4A1D696u};
    static const float offset[2] = {2.0f, 1.0f};
    void *made = effect("table", id), *image;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("table.default", image, offset);
    {
        static const float value[] = {1.0f, 0.0f};
        set("table.set", made, 0, value, sizeof value);
        drawn("table", image, offset);
    }
    {
        static const float value[] = {0.0f, 0.25f, 1.0f};
        set("table.set", made, 2, value, sizeof value);
        drawn("table", image, offset);
    }
    {
        static const float value[] = {0.2f, 0.8f, 0.4f, 0.6f, 0.1f};
        set("table.set", made, 4, value, sizeof value);
        drawn("table", image, offset);
    }
    {
        static const float value[] = {0.5f, 1.0f};
        set("table.set", made, 6, value, sizeof value);
        drawn("table", image, offset);
    }
    release_line("table.image.release", image);
    release_line("table.release", made);
}

static void discrete(void) {
    static const DWORD id[4] = {0x90866FCDu, 0x454B488Eu, 0x04E506AFu, 0x6CC3661Bu};
    static const float offset[2] = {2.0f, 1.0f};
    void *made = effect("discrete", id), *image;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("discrete.default", image, offset);
    {
        static const float value[] = {1.0f, 0.0f};
        set("discrete.set", made, 0, value, sizeof value);
        drawn("discrete", image, offset);
    }
    {
        static const float value[] = {0.0f, 0.25f, 1.0f};
        set("discrete.set", made, 2, value, sizeof value);
        drawn("discrete", image, offset);
    }
    {
        static const float value[] = {0.2f, 0.8f, 0.4f, 0.6f, 0.1f};
        set("discrete.set", made, 4, value, sizeof value);
        drawn("discrete", image, offset);
    }
    {
        static const float value[] = {0.5f, 1.0f};
        set("discrete.set", made, 6, value, sizeof value);
        drawn("discrete", image, offset);
    }
    release_line("discrete.image.release", image);
    release_line("discrete.release", made);
}

static void premultiply(void) {
    static const DWORD id[4] = {0x06EAB419u, 0x4018DEEDu, 0x1D3ED280u, 0xB2DE1A47u};
    static const float offset[2] = {2.0f, 1.0f};
    void *made = effect("premultiply", id), *image;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("premultiply.default", image, offset);
    release_line("premultiply.image.release", image);
    release_line("premultiply.release", made);
}

static void unpremultiply(void) {
    static const DWORD id[4] = {0xFB9AC489u, 0x41EDAD8Du, 0x63BB9999u, 0xF710D147u};
    static const float offset[2] = {2.0f, 1.0f};
    void *made = effect("unpremultiply", id), *image;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("unpremultiply.default", image, offset);
    release_line("unpremultiply.image.release", image);
    release_line("unpremultiply.release", made);
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dtransfer");
    texture = texture_new(8, 8, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    below = shaded("below", 4, 4, 1);
    brightness();
    linear();
    gamma();
    table();
    discrete();
    premultiply();
    unpremultiply();
    release_line("below.release", below);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2dtransfer");
    ExitProcess(42);
}
