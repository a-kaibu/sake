/*
 * 透けを見ない BGRX のビットマップを描いたときの画素。透けのバイトの違う画素を持つ元を、黒でない色で消した面へ、
 * DrawBitmap・ビットマップのブラシ・DrawImage で描いて面の画素を書く。
 */
#include "d2ddevice.h"

#define CONTEXT_DRAW_IMAGE 83

static void *device, *context;
static void *texture, *target;
static void *bitmap;

static const DWORD back[4] = {0x3F800000u, ZERO, 0x3F000000u, 0x3F800000u};

static void finished(const char *name) {
    line(name, end(context));
    texture_rows("  drawn", texture, 8, 4, BGRA);
}

static void cleared(void) {
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)back);
}

static void drawn(const char *name, DWORD opacity, DWORD interpolation, const DWORD *destination) {
    cleared();
    SLOT(CALL5, context, TARGET_DRAW_BITMAP)(context, (DWORD)bitmap, (DWORD)destination, opacity, interpolation, 0);
    finished(name);
}

static void brushed(const char *name) {
    static const DWORD area[4] = {ZERO, ZERO, 0x41000000u, 0x40800000u};
    void *brush = NULL;
    line("brush", SLOT(CALL4, context, TARGET_CREATE_BITMAP_BRUSH)(context, (DWORD)bitmap, 0, 0, (DWORD)&brush));
    cleared();
    SLOT(CALL2, context, TARGET_FILL_RECTANGLE)(context, (DWORD)area, (DWORD)brush);
    finished(name);
    release_line("brush.release", brush);
}

static void imaged(const char *name) {
    cleared();
    SLOT(CALL5, context, CONTEXT_DRAW_IMAGE)(context, (DWORD)bitmap, 0, 0, 0, 0);
    finished(name);
}

void entry(void) {
    static const DWORD pixels[8] = {0xFF102030u, 0x80402010u, 0x00FFFFFFu, 0xC0604020u, 0x000000FFu, 0x0000FF00u, 0x00FF0000u, 0x40404040u};
    static const DWORD properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 1, 0};
    static const DWORD opaque[6] = {88, 3, 0, 0, 0, 0};
    static const DWORD large[4] = {ZERO, ZERO, 0x41000000u, 0x40800000u};
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dbgrx");
    device = device_new();
    context = context_new(device, 0);
    texture = texture_new(8, 4, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    target = shared("target", context, surface, properties);
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)target);
    line("bitmap", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, (DWORD)pixels, 16, (DWORD)opaque, (DWORD)&bitmap));
    drawn("whole", ONE, 0, 0);
    drawn("half", 0x3F000000u, 0, 0);
    drawn("nearest", ONE, 0, large);
    drawn("linear", ONE, 1, large);
    drawn("linear half", 0x3F000000u, 1, large);
    brushed("filled");
    imaged("image");
    release_line("bitmap.release", bitmap);
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, 0);
    release_line("target.release", target);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2dbgrx");
    ExitProcess(42);
}
