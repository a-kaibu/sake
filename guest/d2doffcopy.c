/*
 * 装置の文脈の TARGET のビットマップに、CopyFromMemory と CopyFromBitmap で写し、写した画素を DrawBitmap で面に描いて見る。
 * 面を持たないビットマップとの間の写しと、描いた後の写し元を見る。
 */
#include "d2ddevice.h"

static void *context;
static void *texture, *screen, *first, *second, *plain;

static const DWORD black[4] = {ZERO, ZERO, ZERO, 0x3F800000u};
static const DWORD red[4] = {0x3F800000u, ZERO, ZERO, 0x3F800000u};
static const DWORD green[4] = {ZERO, 0x3F800000u, ZERO, 0x3F800000u};
static const DWORD pixels[8] = {
    0xFF102030u, 0x80402000u, 0xFF708090u, 0x00000000u,
    0xFFA0B0C0u, 0xFFD0E0F0u, 0x40101010u, 0xFF0000FFu,
};
static const DWORD moved_to[2] = {1, 1};
static const DWORD top_row[4] = {0, 0, 3, 1};
static const DWORD outside[4] = {2, 0, 9, 9};

static void aimed(void *bitmap) {
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)bitmap);
}

static void cleared(void *bitmap, const DWORD *color) {
    aimed(bitmap);
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)color);
    line("cleared", end(context));
    aimed(screen);
}

static void shown(const char *name, void *bitmap) {
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)black);
    SLOT(CALL5, context, TARGET_DRAW_BITMAP)(context, (DWORD)bitmap, 0, ONE, 0, 0);
    line(name, end(context));
    texture_rows("  drawn", texture, 8, 4, BGRA);
}

static void memory(const char *name, void *to, const DWORD *place, const DWORD *from, DWORD pitch) {
    line(name, SLOT(CALL3, to, BITMAP_COPY_FROM_MEMORY)(to, (DWORD)place, (DWORD)from, pitch));
}

static void copied(const char *name, void *to, const DWORD *at, void *from, const DWORD *source) {
    line(name, SLOT(CALL3, to, BITMAP_COPY_FROM_BITMAP)(to, (DWORD)at, (DWORD)from, (DWORD)source));
}

void entry(void) {
    static const DWORD target_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 1, 0};
    static const DWORD plain_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 0, 0};
    void *device, *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2doffcopy");
    device = device_new();
    context = context_new(device, 0);
    texture = texture_new(8, 4, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    screen = shared("screen", context, surface, target_properties);
    line("first", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, 0, 0, (DWORD)target_properties, (DWORD)&first));
    line("second", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, 0, 0, (DWORD)target_properties, (DWORD)&second));
    line("plain", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, 0, 0, (DWORD)plain_properties, (DWORD)&plain));

    cleared(first, red);
    memory("memory.part", first, top_row, pixels, 16);
    shown("after memory.part", first);
    memory("memory.whole", first, 0, pixels, 16);
    shown("after memory.whole", first);
    memory("memory.outside", first, outside, pixels, 16);
    shown("after memory.outside", first);

    copied("plain from target", plain, 0, first, 0);
    shown("after plain from target", plain);
    cleared(second, green);
    copied("target from target", second, moved_to, first, top_row);
    shown("after target from target", second);
    memory("plain.memory", plain, 0, pixels, 16);
    copied("target from plain", second, 0, plain, outside);
    shown("after target from plain", second);
    copied("target itself", second, 0, second, 0);

    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)black);
    SLOT(CALL5, context, TARGET_DRAW_BITMAP)(context, (DWORD)first, 0, ONE, 0, 0);
    memory("memory while painted", first, 0, pixels + 4, 0);
    line("painted before copy", end(context));
    texture_rows("  drawn", texture, 8, 4, BGRA);

    aimed(first);
    begin(context);
    memory("memory while target", first, 0, pixels, 16);
    copied("copy while target", first, 0, plain, 0);
    line("target drawn", end(context));
    aimed(screen);
    shown("after while target", first);

    aimed(first);
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)red);
    memory("memory after clear", first, top_row, pixels, 16);
    line("cleared then written", end(context));
    aimed(screen);
    shown("after memory after clear", first);

    aimed(first);
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)green);
    copied("copy after clear", plain, 0, first, 0);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)red);
    line("cleared then read", end(context));
    aimed(screen);
    shown("plain after copy after clear", plain);

    aimed(NULL);
    release_line("plain.release", plain);
    release_line("first.release", first);
    release_line("second.release", second);
    release_line("screen.release", screen);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2doffcopy");
    ExitProcess(42);
}
