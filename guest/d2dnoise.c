/*
 * 装置の文脈の CreateEffect。ノイズ (Turbulence) のエフェクトの出力を DrawImage した画素を見る。
 */
#include "d2ddevice.h"
#include "d2dpaint.h"

#define CONTEXT_DRAW_IMAGE 83

static void *context, *texture;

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

static void noise(void) {
    static const DWORD id[4] = {0xCF2BB6AEu, 0x4AD7889Au, 0xFDA229BAu, 0xC99F2C73u};
    static const float offset[2] = {0.0f, 0.0f}, size[2] = {8.0f, 8.0f}, moved[2] = {3.0f, 5.0f};
    static const float frequencies[][2] = {{0.25f, 0.25f}, {0.5f, 0.125f}, {0.1f, 0.3f}};
    static const DWORD one = 1, two = 2, four = 4, seeds[] = {0, 1, 12345}, sum = 0, turbulence = 1, yes = 1, no = 0;
    void *made = effect("noise", id), *image;
    DWORD i, j;
    if (made == NULL) return;
    image = output(made);
    set("noise.size", made, 1, size, 8);
    drawn("noise.default", image, offset);
    for (i = 0; i < sizeof frequencies / sizeof frequencies[0]; i++) {
        set("noise.frequency", made, 2, frequencies[i], 8);
        drawn("noise", image, offset);
    }
    set("noise.frequency", made, 2, frequencies[0], 8);
    for (j = 0; j < sizeof seeds / sizeof seeds[0]; j++) {
        set("noise.seed", made, 4, &seeds[j], 4);
        set("noise.octaves", made, 3, &one, 4);
        set("noise.type", made, 5, &sum, 4);
        drawn("noise", image, offset);
        set("noise.type", made, 5, &turbulence, 4);
        drawn("noise", image, offset);
        set("noise.octaves", made, 3, &two, 4);
        drawn("noise", image, offset);
    }
    set("noise.octaves", made, 3, &four, 4);
    drawn("noise", image, offset);
    set("noise.stitch", made, 6, &yes, 4);
    drawn("noise", image, offset);
    set("noise.stitch", made, 6, &no, 4);
    set("noise.offset", made, 0, moved, 8);
    drawn("noise", image, offset);
    {
        static const DWORD more[] = {9999, 10000, 10001, 100000, 0xFFFFFFFFu}, eight = 8;
        static const float fine[2] = {0.75f, 0.0625f}, narrow[2] = {6.0f, 7.0f}, start[2] = {0.0f, 0.0f};
        set("noise.offset", made, 0, start, 8);
        for (j = 0; j < sizeof more / sizeof more[0]; j++) {
            set("noise.seed", made, 4, &more[j], 4);
            drawn("noise", image, offset);
        }
        set("noise.seed", made, 4, &seeds[0], 4);
        set("noise.frequency", made, 2, fine, 8);
        set("noise.octaves", made, 3, &eight, 4);
        drawn("noise", image, offset);
        set("noise.frequency", made, 2, frequencies[0], 8);
        set("noise.octaves", made, 3, &one, 4);
        set("noise.size", made, 1, narrow, 8);
        set("noise.stitch", made, 6, &yes, 4);
        drawn("noise", image, offset);
        set("noise.stitch", made, 6, &no, 4);
        drawn("noise", image, offset);
    }
    release_line("noise.image.release", image);
    release_line("noise.release", made);
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dnoise");
    texture = texture_new(8, 8, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    noise();
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2dnoise");
    ExitProcess(42);
}
