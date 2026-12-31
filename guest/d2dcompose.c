/*
 * 装置の文脈の CreateEffect。Composite と Crop の出力を DrawImage した画素を見る。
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

/* 透けと色を画素ごとに変えた絵 (透けを掛けた色)。`seed` で並びを変える。 */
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

static void composite(void) {
    static const DWORD composite_id[4] = {0x48FC9F51u, 0x48F1F6ACu, 0x283B588Bu, 0x6DF746ACu};
    static const float offset[2] = {2.0f, 1.0f};
    void *made = effect("composite", composite_id), *image;
    DWORD mode;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 1, (DWORD)above, 1);
    image = output(made);
    drawn("composite.default", image, NULL);
    for (mode = 0; mode < 13; mode++) {
        set("composite.set", made, 0, &mode, 4);
        drawn("composite", image, NULL);
    }
    mode = 0;
    set("composite.set", made, 0, &mode, 4);
    drawn("composite.shifted", image, offset);
    release_line("composite.image.release", image);
    release_line("composite.release", made);
    line("above.after", references(above));
}

static void crop(void) {
    static const DWORD crop_id[4] = {0xE23F7110u, 0x43240E9Au, 0x2C6A47AFu, 0x5BF3460Cu};
    static const float offset[2] = {2.0f, 1.0f};
    static const float rects[][4] = {
        {1.0f, 1.0f, 3.0f, 3.0f}, {-2.0f, -1.0f, 2.0f, 2.0f}, {2.0f, 0.0f, 9.0f, 9.0f}, {0.0f, 0.0f, 0.0f, 0.0f}, {0.5f, 0.25f, 2.5f, 3.75f}, {3.0f, 3.0f, 1.0f, 1.0f},
    };
    void *made = effect("crop", crop_id), *image;
    DWORD i;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("crop.default", image, offset);
    for (i = 0; i < sizeof rects / sizeof rects[0]; i++) {
        set("crop.set", made, 0, rects[i], 16);
        drawn("crop", image, offset);
    }
    release_line("crop.image.release", image);
    release_line("crop.release", made);
}

/* 別の効果の出力を入力にする: 一色の塗りを絵の形に切り抜く (SOURCE_IN)。 */
static void chained(void) {
    static const DWORD composite_id[4] = {0x48FC9F51u, 0x48F1F6ACu, 0x283B588Bu, 0x6DF746ACu};
    static const DWORD flood_id[4] = {0x61C23C20u, 0x4D8EAE69u, 0x0750CF94u, 0xF238F68Du};
    static const float color[4] = {0.2f, 0.4f, 0.6f, 1.0f};
    static const DWORD mode = 2;
    void *flood = effect("flood", flood_id), *made = effect("composite", composite_id), *painted, *image;
    if (flood == NULL || made == NULL) return;
    set("flood.set", flood, 0, color, 16);
    painted = output(flood);
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)above, 1);
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 1, (DWORD)painted, 1);
    set("composite.set", made, 0, &mode, 4);
    line("flood.bound", references(flood));
    image = output(made);
    drawn("chained", image, NULL);
    release_line("chained.image.release", image);
    release_line("chained.release", made);
    line("flood.after", references(flood));
    release_line("painted.release", painted);
    release_line("flood.release", flood);
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dcompose");
    texture = texture_new(8, 6, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    below = shaded("below", 4, 4, 1);
    above = shaded("above", 3, 5, 2);
    composite();
    crop();
    chained();
    release_line("below.release", below);
    release_line("above.release", above);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2dcompose");
    ExitProcess(42);
}
