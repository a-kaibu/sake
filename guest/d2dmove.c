/*
 * 装置の文脈の CreateEffect。拡大縮小 (Scale)、切り出し (Atlas)、ずらし (DisplacementMap) のエフェクトの出力を DrawImage した画素を見る。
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

static void scale(void) {
    static const DWORD id[4] = {0x9DAF9369u, 0x4D0E3846u, 0x600C4EA4u, 0xD7A53479u};
    static const float offset[2] = {2.0f, 2.0f};
    void *made = effect("scale", id), *image;
    DWORD i;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("scale.default", image, offset);
    {
        static const float scales[][2] = {{2.0f, 2.0f}, {1.0f, 2.0f}, {0.5f, 0.5f}, {1.5f, 1.5f}, {0.75f, 1.0f}};
        static const float center[2] = {2.0f, 2.0f}, zero[2] = {0.0f, 0.0f};
        static const DWORD nearest = 0, linear = 1, hard = 1, soft = 0;
        for (i = 0; i < sizeof scales / sizeof scales[0]; i++) {
            set("scale.set", made, 0, scales[i], 8);
            set("scale.interpolation", made, 2, &linear, 4);
            drawn("scale", image, offset);
            set("scale.interpolation", made, 2, &nearest, 4);
            drawn("scale", image, offset);
        }
        set("scale.set", made, 0, scales[0], 8);
        set("scale.center", made, 1, center, 8);
        set("scale.interpolation", made, 2, &linear, 4);
        drawn("scale", image, offset);
        set("scale.center", made, 1, zero, 8);
        set("scale.border", made, 3, &hard, 4);
        drawn("scale", image, offset);
        set("scale.border", made, 3, &soft, 4);
    }
    release_line("scale.image.release", image);
    release_line("scale.release", made);
}

static void atlas(void) {
    static const DWORD id[4] = {0x913E2BE4u, 0x4FE2FDCFu, 0x5424F0A5u, 0x08F44FF1u};
    static const float offset[2] = {2.0f, 2.0f};
    void *made = effect("atlas", id), *image;
    DWORD i;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("atlas.default", image, offset);
    {
        static const float rects[][4] = {{0.0f, 0.0f, 2.0f, 2.0f}, {1.0f, 1.0f, 3.0f, 4.0f}, {2.0f, 0.0f, 4.0f, 2.0f}, {0.0f, 0.0f, 8.0f, 8.0f}};
        for (i = 0; i < sizeof rects / sizeof rects[0]; i++) {
            set("atlas.set", made, 0, rects[i], 16);
            drawn("atlas", image, offset);
        }
    }
    release_line("atlas.image.release", image);
    release_line("atlas.release", made);
}

static void displacement(void) {
    static const DWORD id[4] = {0xEDC48364u, 0x41110417u, 0x84435094u, 0x90F8A95Fu};
    static const float offset[2] = {2.0f, 2.0f};
    void *made = effect("displacement", id), *image;
    DWORD i;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 1, (DWORD)above, 1);
    image = output(made);
    drawn("displacement.default", image, offset);
    {
        static const float scales[] = {0.0f, 2.0f, 4.0f, -2.0f, 8.0f};
        static const DWORD channels[][2] = {{3, 3}, {0, 1}, {2, 3}};
        DWORD j;
        for (j = 0; j < sizeof channels / sizeof channels[0]; j++) {
            set("displacement.x", made, 1, &channels[j][0], 4);
            set("displacement.y", made, 2, &channels[j][1], 4);
            for (i = 0; i < sizeof scales / sizeof scales[0]; i++) {
                set("displacement.scale", made, 0, &scales[i], 4);
                drawn("displacement", image, offset);
            }
        }
    }
    release_line("displacement.image.release", image);
    release_line("displacement.release", made);
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dmove");
    texture = texture_new(8, 8, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    below = shaded("below", 4, 4, 1);
    above = shaded("above", 4, 4, 2);
    scale();
    atlas();
    displacement();
    release_line("above.release", above);
    release_line("below.release", below);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2dmove");
    ExitProcess(42);
}
