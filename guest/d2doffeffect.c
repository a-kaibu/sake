/*
 * 装置の文脈で、TARGET のビットマップに描いてから、そのビットマップをエフェクトの入力にして DrawImage する。
 * 入力にした後の描き直しと、入力が二つの合成を見る。
 */
#include "d2ddevice.h"

#define CONTEXT_DRAW_IMAGE 83

static void *context;
static void *texture, *screen, *first, *second;

static const DWORD black[4] = {ZERO, ZERO, ZERO, 0x3F800000u};
static const DWORD red[4] = {0x3F800000u, ZERO, ZERO, 0x3F800000u};
static const DWORD green[4] = {ZERO, 0x3F800000u, ZERO, 0x3F800000u};
static const DWORD blue[4] = {ZERO, ZERO, 0x3F800000u, 0x3F000000u};
static const DWORD white[4] = {0x3E800000u, 0x3E800000u, 0x3E800000u, 0x3E800000u};
/* 左上の 2 x 1 画素。 */
static const DWORD corner[4] = {ZERO, ZERO, 0x40000000u, 0x3F800000u};

static void aimed(void *bitmap) {
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)bitmap);
}

static void clear(const DWORD *color) {
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)color);
}

static void patterned(void *bitmap, const DWORD *back, const DWORD *front) {
    aimed(bitmap);
    begin(context);
    clear(back);
    SLOT(CALL2, context, TARGET_PUSH_AXIS_ALIGNED_CLIP)(context, (DWORD)corner, 0);
    clear(front);
    SLOT(CALL0, context, TARGET_POP_AXIS_ALIGNED_CLIP)(context);
    line("offscreen drawn", end(context));
    aimed(screen);
}

static void drawn(const char *name, void *image) {
    begin(context);
    clear(black);
    SLOT(CALL5, context, CONTEXT_DRAW_IMAGE)(context, (DWORD)image, 0, 0, 0, 0);
    line(name, end(context));
    texture_rows("  drawn", texture, 8, 4, BGRA);
}

static void *effect(const char *name, const DWORD *clsid) {
    void *made = NULL;
    line(name, SLOT(CALL2, context, CONTEXT_CREATE_EFFECT)(context, (DWORD)clsid, (DWORD)&made));
    return made;
}

static void *output(void *from) {
    void *image = NULL;
    SLOT(CALL1, from, EFFECT_GET_OUTPUT)(from, (DWORD)&image);
    return image;
}

void entry(void) {
    static const DWORD properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 1, 0};
    static const DWORD matrix_id[4] = {0x921F03D6u, 0x47DF641Cu, 0xBBB42D85u, 0x11AE5361u};
    static const DWORD composite_id[4] = {0x48FC9F51u, 0x48F1F6ACu, 0x283B588Bu, 0x6DF746ACu};
    static const float swap[20] = {0, 0, 1, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0};
    void *device, *surface, *colored, *both, *image, *joined;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2doffeffect");
    device = device_new();
    context = context_new(device, 0);
    texture = texture_new(8, 4, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    screen = shared("screen", context, surface, properties);
    line("first", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, 0, 0, (DWORD)properties, (DWORD)&first));
    line("second", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 3, 3, 0, 0, (DWORD)properties, (DWORD)&second));

    patterned(first, red, green);
    colored = effect("matrix", matrix_id);
    line("matrix.input", (SLOT(CALL3, colored, EFFECT_SET_INPUT)(colored, 0, (DWORD)first, 1), 0));
    line("matrix.set", SLOT(CALL4, colored, EFFECT_SET_VALUE)(colored, 0, 0, (DWORD)swap, 80));
    image = output(colored);
    drawn("matrix", image);
    patterned(first, blue, red);
    drawn("matrix redrawn", image);

    patterned(second, white, blue);
    both = effect("composite", composite_id);
    SLOT(CALL3, both, EFFECT_SET_INPUT)(both, 0, (DWORD)first, 1);
    SLOT(CALL3, both, EFFECT_SET_INPUT)(both, 1, (DWORD)second, 1);
    joined = output(both);
    drawn("composite", joined);
    SLOT(CALL3, both, EFFECT_SET_INPUT)(both, 1, (DWORD)first, 1);
    drawn("composite same", joined);

    begin(context);
    clear(black);
    SLOT(CALL5, context, CONTEXT_DRAW_IMAGE)(context, (DWORD)image, 0, 0, 0, 0);
    aimed(first);
    clear(green);
    aimed(screen);
    line("painted before redraw", end(context));
    texture_rows("  drawn", texture, 8, 4, BGRA);

    release_line("joined.release", joined);
    release_line("composite.release", both);
    release_line("image.release", image);
    release_line("matrix.release", colored);
    aimed(NULL);
    release_line("first.release", first);
    release_line("second.release", second);
    release_line("screen.release", screen);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2doffeffect");
    ExitProcess(42);
}
