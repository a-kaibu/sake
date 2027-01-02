/*
 * 装置の文脈で、TARGET のビットマップに描いてから、そのビットマップのブラシで塗る。塗り方の違うブラシと、
 * 描き直した後の塗りで、面の画素を書く。
 */
#include "d2ddevice.h"

static void *context;
static void *texture, *screen, *offscreen, *brush;

static const DWORD black[4] = {ZERO, ZERO, ZERO, 0x3F800000u};
static const DWORD red[4] = {0x3F800000u, ZERO, ZERO, 0x3F800000u};
static const DWORD green[4] = {ZERO, 0x3F800000u, ZERO, 0x3F800000u};
static const DWORD blue[4] = {ZERO, ZERO, 0x3F800000u, 0x3F000000u};
/* 全面と、左上の 2 x 1 画素。 */
static const DWORD whole[4] = {ZERO, ZERO, 0x41000000u, 0x40800000u};
static const DWORD corner[4] = {ZERO, ZERO, 0x40000000u, 0x3F800000u};

static void aimed(void *bitmap) {
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)bitmap);
}

static void clear(const DWORD *color) {
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)color);
}

static void patterned(const DWORD *back, const DWORD *front) {
    aimed(offscreen);
    begin(context);
    clear(back);
    SLOT(CALL2, context, TARGET_PUSH_AXIS_ALIGNED_CLIP)(context, (DWORD)corner, 0);
    clear(front);
    SLOT(CALL0, context, TARGET_POP_AXIS_ALIGNED_CLIP)(context);
    line("offscreen drawn", end(context));
    aimed(screen);
}

static void filled(const char *name) {
    begin(context);
    clear(black);
    SLOT(CALL2, context, TARGET_FILL_RECTANGLE)(context, (DWORD)whole, (DWORD)brush);
    line(name, end(context));
    texture_rows("  drawn", texture, 8, 4, BGRA);
}

static void made(const char *name, DWORD across, DWORD down) {
    DWORD modes[3];
    modes[0] = across;
    modes[1] = down;
    modes[2] = 0;
    brush = NULL;
    line(name, SLOT(CALL4, context, TARGET_CREATE_BITMAP_BRUSH)(context, (DWORD)offscreen, (DWORD)modes, 0, (DWORD)&brush));
}

void entry(void) {
    static const DWORD properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 1, 0};
    void *device, *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2doffbrush");
    device = device_new();
    context = context_new(device, 0);
    texture = texture_new(8, 4, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    screen = shared("screen", context, surface, properties);
    line("offscreen", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, 0, 0, (DWORD)properties, (DWORD)&offscreen));

    made("clamped", 0, 0);
    patterned(red, green);
    filled("clamp");
    patterned(blue, red);
    filled("redrawn");
    release_line("brush.release", brush);

    made("wrapped", 1, 2);
    filled("wrap mirror");

    begin(context);
    clear(black);
    SLOT(CALL2, context, TARGET_FILL_RECTANGLE)(context, (DWORD)whole, (DWORD)brush);
    aimed(offscreen);
    clear(green);
    aimed(screen);
    line("painted before redraw", end(context));
    texture_rows("  drawn", texture, 8, 4, BGRA);
    release_line("wrapped.release", brush);

    aimed(NULL);
    release_line("offscreen.release", offscreen);
    release_line("screen.release", screen);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2doffbrush");
    ExitProcess(42);
}
