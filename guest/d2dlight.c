/*
 * 装置の文脈の CreateEffect。平行光と点光源の照明のエフェクトの出力を DrawImage した画素を見る。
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

static void diffuse(void) {
    static const DWORD id[4] = {0x3E7EFD62u, 0x46D4A32Du, 0x78523CA8u, 0x54C99A88u};
    static const float offset[2] = {1.0f, 1.0f};
    void *made = effect("diffuse", id), *image;
    DWORD i;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("diffuse.default", image, offset);
    {
        static const float azimuths[] = {0.0f, 90.0f, 225.0f}, elevations[] = {90.0f, 45.0f, 30.0f};
        static const float scale = 4.0f, flat = 0.0f;
        for (i = 0; i < 3; i++) {
            set("diffuse.azimuth", made, 0, &azimuths[i], 4);
            set("diffuse.elevation", made, 1, &elevations[i], 4);
            drawn("diffuse", image, offset);
        }
        set("diffuse.surface", made, 3, &flat, 4);
        drawn("diffuse", image, offset);
        set("diffuse.surface", made, 3, &scale, 4);
        drawn("diffuse", image, offset);
        {
            static const float half = 0.5f, color[3] = {1.0f, 0.5f, 0.25f};
            set("diffuse.constant", made, 2, &half, 4);
            drawn("diffuse", image, offset);
            set("diffuse.color", made, 4, color, 12);
            drawn("diffuse", image, offset);
        }
    }
    release_line("diffuse.image.release", image);
    release_line("diffuse.release", made);
}

static void specular(void) {
    static const DWORD id[4] = {0x428C1EE5u, 0x445077B8u, 0x2172B58Au, 0xDAAB219Cu};
    static const float offset[2] = {1.0f, 1.0f};
    void *made = effect("specular", id), *image;
    DWORD i;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("specular.default", image, offset);
    {
        static const float azimuths[] = {0.0f, 90.0f, 225.0f}, elevations[] = {90.0f, 45.0f, 30.0f};
        static const float scale = 4.0f, flat = 0.0f;
        for (i = 0; i < 3; i++) {
            set("specular.azimuth", made, 0, &azimuths[i], 4);
            set("specular.elevation", made, 1, &elevations[i], 4);
            drawn("specular", image, offset);
        }
        {
            static const float exponents[] = {2.0f, 8.0f}, half = 0.5f, color[3] = {1.0f, 0.5f, 0.25f};
            for (i = 0; i < 2; i++) {
                set("specular.exponent", made, 2, &exponents[i], 4);
                drawn("specular", image, offset);
            }
            set("specular.constant", made, 3, &half, 4);
            drawn("specular", image, offset);
            set("specular.surface", made, 4, &scale, 4);
            drawn("specular", image, offset);
            set("specular.color", made, 5, color, 12);
            drawn("specular", image, offset);
        }
    }
    release_line("specular.image.release", image);
    release_line("specular.release", made);
}

static void point(void) {
    static const DWORD id[4] = {0xB9E303C3u, 0x4F91C08Cu, 0x65387B8Bu, 0x208CC46Bu};
    static const float offset[2] = {1.0f, 1.0f};
    void *made = effect("point", id), *image;
    DWORD i;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("point.default", image, offset);
    {
        static const float places[][3] = {{0.0f, 0.0f, 8.0f}, {3.0f, 3.0f, 4.0f}, {10.0f, 2.0f, 16.0f}};
        static const float scale = 4.0f;
        for (i = 0; i < 3; i++) {
            set("point.position", made, 0, places[i], 12);
            drawn("point", image, offset);
        }
        set("point.surface", made, 2, &scale, 4);
        drawn("point", image, offset);
    }
    release_line("point.image.release", image);
    release_line("point.release", made);
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dlight");
    texture = texture_new(8, 8, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    below = shaded("below", 6, 6, 1);
    diffuse();
    specular();
    point();
    release_line("below.release", below);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2dlight");
    ExitProcess(42);
}
