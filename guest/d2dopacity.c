/*
 * FillOpacityMask。A8 と BGRA のマスクで単色のブラシを塗った画素を、描く先と元の長方形、内容の種類、
 * アンチエイリアスの方式を変えて読む。
 */
#include "d2ddevice.h"

/* ID2D1DeviceContext::FillOpacityMask (1.1) の番号。 */
#define CONTEXT_FILL_OPACITY_MASK 91
#define A8 65u
#define ALIASED 1u

static void *context;
static void *screen, *reader, *mask, *colored, *ink;

static const DWORD blue[4] = {ZERO, ZERO, 0x3F800000u, 0x3F800000u};
static const DWORD orange[4] = {0x3F800000u, 0x3F000000u, ZERO, 0x3F400000u};
static const unsigned char alphas[16] = {0x00, 0x01, 0x40, 0x7F, 0x80, 0x81, 0xC0, 0xFE, 0xFF, 0x33, 0x55, 0x99, 0xAA, 0x10, 0xEF, 0x66};
static const DWORD texels[4] = {0xFFFF0000u, 0x80008000u, 0x00000000u, 0x40000040u};

static void read(const char *name) {
    DWORD rect[2] = {0, 0};
    const DWORD *bits;
    DWORD y;
    line(name, SLOT(CALL3, reader, BITMAP_COPY_FROM_BITMAP)(reader, 0, (DWORD)screen, 0));
    line("  map", SLOT(CALL2, reader, BITMAP_MAP)(reader, 1, (DWORD)rect));
    bits = (const DWORD *)rect[1];
    for (y = 0; y < 8; y++) words("", bits + y * (rect[0] / 4), 8);
    line("  unmap", SLOT(CALL0, reader, BITMAP_UNMAP)(reader));
}

static void opened(DWORD antialias) {
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)blue);
    SLOT(CALL1, context, TARGET_SET_ANTIALIAS_MODE)(context, antialias);
}

static void old(const char *name, DWORD antialias, void *shape, DWORD content, const DWORD *to, const DWORD *from) {
    opened(antialias);
    SLOT(CALL5, context, TARGET_FILL_OPACITY_MASK)(context, (DWORD)shape, (DWORD)ink, content, (DWORD)to, (DWORD)from);
    line(name, end(context));
    read("  read");
}

static void offscreen(void) {
    static const DWORD whole[2] = {0x41000000u, 0x41000000u};
    static const DWORD pixels[2] = {8, 8};
    static const DWORD to[4] = {0x3F800000u, 0x3F800000u, 0x40A00000u, 0x40A00000u};
    void *target = NULL, *drawn = NULL;
    line("offscreen", SLOT(CALL5, context, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(context, (DWORD)whole, (DWORD)pixels, 0, 0, (DWORD)&target));
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)blue);
    SLOT(CALL1, target, TARGET_SET_ANTIALIAS_MODE)(target, ALIASED);
    SLOT(CALL5, target, TARGET_FILL_OPACITY_MASK)(target, (DWORD)mask, (DWORD)ink, 0, (DWORD)to, 0);
    line("offscreen.end", end(target));
    line("offscreen.bitmap", SLOT(CALL1, target, TARGET_GET_BITMAP)(target, (DWORD)&drawn));
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)screen);
    line("offscreen.copy", SLOT(CALL3, screen, BITMAP_COPY_FROM_BITMAP)(screen, 0, (DWORD)drawn, 0));
    read("offscreen.read");
    release_line("offscreen.bitmap.release", drawn);
    release_line("offscreen.release", target);
}

static void newer(const char *name, void *shape, const DWORD *to, const DWORD *from) {
    opened(ALIASED);
    SLOT(CALL4, context, CONTEXT_FILL_OPACITY_MASK)(context, (DWORD)shape, (DWORD)ink, (DWORD)to, (DWORD)from);
    line(name, end(context));
    read("  read");
}

void entry(void) {
    static const DWORD target_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 1, 0};
    static const DWORD reader_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 6, 0};
    static const DWORD mask_properties[6] = {A8, PREMULTIPLIED, 0, 0, 0, 0};
    static const DWORD colored_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 0, 0};
    static const DWORD same[4] = {0, 0, 0x40800000u, 0x40800000u};
    static const DWORD shifted[4] = {0x3F800000u, 0x40000000u, 0x40A00000u, 0x40C00000u};
    static const DWORD doubled[4] = {0, 0, 0x41000000u, 0x41000000u};
    static const DWORD fractional[4] = {0x3FA00000u, 0x3FC00000u, 0x40A80000u, 0x40B00000u};
    static const DWORD part[4] = {0x3F800000u, 0x3F800000u, 0x40400000u, 0x40400000u};
    static const DWORD beyond[4] = {0x40000000u, 0x40000000u, 0x40C00000u, 0x40C00000u};
    static const DWORD backwards[4] = {0x40800000u, 0, 0, 0x40800000u};
    static const DWORD size[2] = {4, 4}, small[2] = {2, 2};
    void *device;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dopacity");
    device = device_new();
    context = context_new(device, 0);
    line("screen", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 8, 8, 0, 0, (DWORD)target_properties, (DWORD)&screen));
    line("reader", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 8, 8, 0, 0, (DWORD)reader_properties, (DWORD)&reader));
    line("mask", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, size[0], size[1], (DWORD)alphas, 4, (DWORD)mask_properties, (DWORD)&mask));
    line("colored", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, small[0], small[1], (DWORD)texels, 8, (DWORD)colored_properties, (DWORD)&colored));
    line("ink", SLOT(CALL3, context, TARGET_CREATE_SOLID_COLOR_BRUSH)(context, (DWORD)orange, 0, (DWORD)&ink));
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)screen);

    old("antialiased", 0, mask, 0, same, same);
    old("whole", ALIASED, mask, 0, 0, 0);
    old("same", ALIASED, mask, 0, same, same);
    old("text.natural", ALIASED, mask, 1, same, same);
    old("text.gdi", ALIASED, mask, 2, same, same);
    old("content.bad", ALIASED, mask, 3, same, same);
    old("shifted", ALIASED, mask, 0, shifted, 0);
    old("doubled", ALIASED, mask, 0, doubled, same);
    old("fractional", ALIASED, mask, 0, fractional, same);
    old("part", ALIASED, mask, 0, shifted, part);
    old("beyond", ALIASED, mask, 0, same, beyond);
    old("backwards", ALIASED, mask, 0, backwards, same);
    old("colored", ALIASED, colored, 0, same, 0);
    newer("newer.whole", mask, 0, 0);
    newer("newer.shifted", mask, shifted, part);
    newer("newer.part", mask, 0, part);
    newer("newer.colored", colored, 0, 0);
    offscreen();

    release_line("ink.release", ink);
    release_line("colored.release", colored);
    release_line("mask.release", mask);
    release_line("reader.release", reader);
    release_line("screen.release", screen);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2dopacity");
    ExitProcess(42);
}
