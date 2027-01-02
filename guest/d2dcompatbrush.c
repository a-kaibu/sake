/*
 * 画面外の描画先 (ID2D1BitmapRenderTarget) で作るビットマップのブラシ。作れる引数と、そのブラシで画面外と元の文脈に
 * 塗った画素を読む。
 */
#include "d2ddevice.h"

static void *context;
static void *offscreen, *screen, *reader, *pattern, *drawn;

static const DWORD blue[4] = {ZERO, ZERO, 0x3F800000u, 0x3F800000u};
static const DWORD pattern_size[2] = {0x40800000u, 0x40800000u};
static const DWORD pattern_pixels[2] = {4, 4};
static const DWORD whole[4] = {0, 0, 0x40800000u, 0x40800000u};
static const DWORD texels[4] = {0xFFFF0000u, 0xFF00FF00u, 0xFF0000FFu, 0x80404040u};

static void read(const char *name, void *from) {
    DWORD rect[2] = {0, 0};
    const DWORD *bits;
    DWORD x, y;
    line(name, SLOT(CALL3, reader, BITMAP_COPY_FROM_BITMAP)(reader, 0, (DWORD)from, 0));
    line("  map", SLOT(CALL2, reader, BITMAP_MAP)(reader, 1, (DWORD)rect));
    bits = (const DWORD *)rect[1];
    for (y = 0; y < 4; y++) {
        for (x = 0; x < 4; x++) line("  pixel", bits[y * (rect[0] / 4) + x]);
    }
    line("  unmap", SLOT(CALL0, reader, BITMAP_UNMAP)(reader));
}

static void *brush_of(const char *name, void *target, void *bitmap, const DWORD *modes) {
    void *made = UNTOUCHED;
    DWORD hr = SLOT(CALL4, target, TARGET_CREATE_BITMAP_BRUSH)(target, (DWORD)bitmap, (DWORD)modes, 0, (DWORD)&made);
    made_line(name, hr, &made);
    return hr == 0 ? made : NULL;
}

static void dropped(const char *name, void *object) {
    if (object != NULL) release_line(name, object);
}

static void filled(const char *name, void *target, void *brush) {
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)blue);
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)whole, (DWORD)brush);
    line(name, end(target));
}

void entry(void) {
    static const DWORD target_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 1, 0};
    static const DWORD reader_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 6, 0};
    static const DWORD plain_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 0, 0};
    static const DWORD wrapped[3] = {1, 2, 0};
    static const DWORD wrong[3] = {3, 0, 0};
    static const DWORD sampled[3] = {0, 0, 2};
    static const DWORD size[2] = {2, 2};
    void *device, *brush, *itself = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dcompatbrush");
    device = device_new();
    context = context_new(device, 0);
    line("screen", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 4, 0, 0, (DWORD)target_properties, (DWORD)&screen));
    line("reader", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 4, 0, 0, (DWORD)reader_properties, (DWORD)&reader));
    line("pattern", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, size[0], size[1], (DWORD)texels, 8, (DWORD)plain_properties, (DWORD)&pattern));
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)screen);
    line("offscreen", SLOT(CALL5, context, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(context, (DWORD)pattern_size, (DWORD)pattern_pixels, 0, 0, (DWORD)&offscreen));

    brush = brush_of("default", offscreen, pattern, 0);
    filled("default.offscreen", offscreen, brush);
    line("get", SLOT(CALL1, offscreen, TARGET_GET_BITMAP)(offscreen, (DWORD)&drawn));
    read("default.read", drawn);
    filled("default.screen", context, brush);
    read("screen.read", screen);
    dropped("default.release", brush);

    brush = brush_of("wrapped", offscreen, pattern, wrapped);
    filled("wrapped.offscreen", offscreen, brush);
    read("wrapped.read", drawn);
    dropped("wrapped.release", brush);

    brush_of("wrong", offscreen, pattern, wrong);
    brush = brush_of("sampled", offscreen, pattern, sampled);
    dropped("sampled.release", brush);
    brush = brush_of("empty", offscreen, NULL, 0);
    dropped("empty.release", brush);

    itself = brush_of("itself", offscreen, drawn, 0);
    filled("itself.screen", context, itself);
    read("itself.read", screen);
    dropped("itself.release", itself);

    release_line("drawn.release", drawn);
    release_line("offscreen.release", offscreen);
    release_line("pattern.release", pattern);
    release_line("reader.release", reader);
    release_line("screen.release", screen);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2dcompatbrush");
    ExitProcess(42);
}
