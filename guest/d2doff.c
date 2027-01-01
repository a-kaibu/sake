/*
 * 装置の文脈で、TARGET のビットマップに描いてから、そのビットマップを別の描く先へ描く。別々の一枚と、一枚の中の
 * 切り替えと、描き直した後で、面の画素を書く。
 */
#include "d2ddevice.h"

static void *context;
static void *texture, *screen, *offscreen;

static const DWORD black[4] = {ZERO, ZERO, ZERO, 0x3F800000u};
static const DWORD red[4] = {0x3F800000u, ZERO, ZERO, 0x3F800000u};
static const DWORD green[4] = {ZERO, 0x3F800000u, ZERO, 0x3F800000u};
static const DWORD blue[4] = {ZERO, ZERO, 0x3F800000u, 0x3F000000u};

static void aimed(void *bitmap) {
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)bitmap);
}

static void clear(const DWORD *color) {
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)color);
}

static void copied(DWORD opacity) {
    SLOT(CALL5, context, TARGET_DRAW_BITMAP)(context, (DWORD)offscreen, 0, opacity, 0, 0);
}

static void finished(const char *name) {
    line(name, end(context));
    texture_rows("  drawn", texture, 8, 4, BGRA);
}

void entry(void) {
    static const DWORD properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 1, 0};
    void *device, *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2doff");
    device = device_new();
    context = context_new(device, 0);
    texture = texture_new(8, 4, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    screen = shared("screen", context, surface, properties);
    line("offscreen", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, 0, 0, (DWORD)properties, (DWORD)&offscreen));

    aimed(screen);
    begin(context);
    clear(black);
    copied(ONE);
    finished("untouched");

    aimed(offscreen);
    begin(context);
    clear(red);
    line("offscreen drawn", end(context));
    aimed(screen);
    begin(context);
    clear(black);
    copied(ONE);
    finished("separate frames");

    begin(context);
    clear(black);
    aimed(offscreen);
    clear(green);
    aimed(screen);
    copied(ONE);
    finished("one frame");

    begin(context);
    clear(black);
    copied(0x3F000000u);
    aimed(offscreen);
    clear(blue);
    aimed(screen);
    finished("redrawn after");

    begin(context);
    clear(red);
    copied(ONE);
    finished("translucent");

    aimed(NULL);
    release_line("offscreen.release", offscreen);
    release_line("screen.release", screen);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2doff");
    ExitProcess(42);
}
