/*
 * 装置の文脈の CreateEffect。並べる (Tile) と縁を伸ばす (Border) エフェクトの出力を DrawImage した画素を見る。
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

static void tile(void) {
    static const DWORD id[4] = {0xB0784138u, 0x4BC53B76u, 0xA20F3BB1u, 0x9F6502ADu};
    static const float offset[2] = {2.0f, 1.0f};
    static const float rects[][4] = {{0.0f, 0.0f, 4.0f, 4.0f}, {0.0f, 0.0f, 2.0f, 3.0f}, {1.0f, 1.0f, 3.0f, 3.0f}, {-1.0f, -1.0f, 3.0f, 2.0f}, {2.0f, 1.0f, 6.0f, 5.0f}};
    void *made = effect("tile", id), *image;
    DWORD i;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("tile.default", image, offset);
    for (i = 0; i < sizeof rects / sizeof rects[0]; i++) {
        set("tile.set", made, 0, rects[i], 16);
        drawn("tile", image, offset);
    }
    release_line("tile.image.release", image);
    release_line("tile.release", made);
}

static void border(void) {
    static const DWORD id[4] = {0x2A2D49C0u, 0x43C74ACFu, 0x4A7C6A8Cu, 0x274D8727u};
    static const float offset[2] = {2.0f, 1.0f};
    void *made = effect("border", id), *image;
    DWORD x, y;
    if (made == NULL) return;
    SLOT(CALL3, made, EFFECT_SET_INPUT)(made, 0, (DWORD)below, 1);
    image = output(made);
    drawn("border.default", image, offset);
    for (x = 0; x < 3; x++) {
        for (y = 0; y < 3; y++) {
            set("border.x", made, 0, &x, 4);
            set("border.y", made, 1, &y, 4);
            drawn("border", image, offset);
        }
    }
    release_line("border.image.release", image);
    release_line("border.release", made);
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dtile");
    texture = texture_new(8, 8, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    below = shaded("below", 4, 4, 1);
    tile();
    border();
    release_line("below.release", below);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2dtile");
    ExitProcess(42);
}
