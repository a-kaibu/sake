/*
 * 装置の文脈の CreateEffect。2D アフィン変換の出力と、整数でない長方形の Crop の出力を DrawImage した画素を見る。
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
    texture_rows(name, texture, 10, 10, BGRA);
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

/* 左上 (2,1) からの変換。行列は m11, m12, m21, m22, dx, dy。 */
static void affine(void) {
    static const DWORD affine_id[4] = {0x6AA97485u, 0x4CFC6354u, 0xA7E48C90u, 0x6CC9624Fu};
    static const float offset[2] = {2.0f, 1.0f};
    static const float matrices[][6] = {
        {1.0f, 0.0f, 0.0f, 1.0f, 2.0f, 1.0f},  {1.0f, 0.0f, 0.0f, 1.0f, 0.5f, 0.0f}, {1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.25f},
        {1.0f, 0.0f, 0.0f, 1.0f, 1.25f, 0.75f}, {2.0f, 0.0f, 0.0f, 2.0f, 0.0f, 0.0f}, {1.5f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f},
        {0.5f, 0.0f, 0.0f, 0.5f, 0.0f, 0.0f},   {0.0f, 1.0f, -1.0f, 0.0f, 4.0f, 0.0f}, {-1.0f, 0.0f, 0.0f, 1.0f, 4.0f, 0.0f},
    };
    void *made = effect("affine", affine_id), *image;
    DWORD i, value;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("affine.default", image, offset);
    for (i = 0; i < sizeof matrices / sizeof matrices[0]; i++) {
        set("affine.matrix", made, 2, matrices[i], 24);
        drawn("affine", image, offset);
    }
    /* 最も近い画素。 */
    value = 0;
    set("affine.interpolation", made, 0, &value, 4);
    for (i = 1; i < 7; i++) {
        set("affine.matrix", made, 2, matrices[i], 24);
        drawn("affine.nearest", image, offset);
    }
    /* 縁を固くする。 */
    value = 1;
    set("affine.interpolation", made, 0, &value, 4);
    set("affine.border", made, 1, &value, 4);
    for (i = 1; i < 7; i++) {
        set("affine.matrix", made, 2, matrices[i], 24);
        drawn("affine.hard", image, offset);
    }
    release_line("affine.image.release", image);
    release_line("affine.release", made);
}

static void crop(void) {
    static const DWORD crop_id[4] = {0xE23F7110u, 0x43240E9Au, 0x2C6A47AFu, 0x5BF3460Cu};
    static const float offset[2] = {2.0f, 1.0f};
    static const float rects[][4] = {
        {0.25f, 0.0f, 4.0f, 4.0f}, {0.5f, 0.0f, 4.0f, 4.0f},  {0.75f, 0.0f, 4.0f, 4.0f}, {1.25f, 0.0f, 4.0f, 4.0f},   {1.5f, 0.0f, 4.0f, 4.0f},
        {0.0f, 0.0f, 2.25f, 4.0f}, {0.0f, 0.0f, 2.5f, 4.0f},  {0.0f, 0.0f, 2.75f, 4.0f}, {0.0f, 0.25f, 4.0f, 4.0f},   {0.0f, 0.5f, 4.0f, 4.0f},
        {0.0f, 0.0f, 4.0f, 2.5f},  {-0.5f, -0.5f, 4.5f, 4.5f}, {1.25f, 1.25f, 1.75f, 1.75f},
    };
    void *made = effect("crop", crop_id), *image;
    DWORD i, value;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    for (i = 0; i < sizeof rects / sizeof rects[0]; i++) {
        set("crop.set", made, 0, rects[i], 16);
        drawn("crop", image, offset);
    }
    value = 1;
    set("crop.border", made, 1, &value, 4);
    for (i = 0; i < sizeof rects / sizeof rects[0]; i++) {
        set("crop.set", made, 0, rects[i], 16);
        drawn("crop.hard", image, offset);
    }
    release_line("crop.image.release", image);
    release_line("crop.release", made);
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2daffine");
    texture = texture_new(10, 10, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    below = shaded("below", 4, 4, 1);
    affine();
    crop();
    release_line("below.release", below);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2daffine");
    ExitProcess(42);
}
