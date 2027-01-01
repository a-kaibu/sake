/*
 * 切り抜きを積んだままの ID2D1DeviceContext::SetTarget の答え。描く先を替える時と外す時に、描く先が替わるか、
 * 後の塗りがどの面のどこに入るか、EndDraw の答えを書く。
 */
#include "d2ddevice.h"

static void *context;
static void *first, *second;
static void *left, *right;

static const DWORD black[4] = {ZERO, ZERO, ZERO, 0x3F800000u};
static const DWORD red[4] = {0x3F800000u, ZERO, ZERO, 0x3F800000u};
static const DWORD green[4] = {ZERO, 0x3F800000u, ZERO, 0x3F800000u};
/* 左上の 2 x 2 画素の切り抜き。 */
static const DWORD corner[4] = {ZERO, ZERO, 0x40000000u, 0x40000000u};

static void push(void) {
    SLOT(CALL2, context, TARGET_PUSH_AXIS_ALIGNED_CLIP)(context, (DWORD)corner, 0);
}

static void pop(void) {
    SLOT(CALL0, context, TARGET_POP_AXIS_ALIGNED_CLIP)(context);
}

static void aimed(void *bitmap) {
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)bitmap);
}

static void clear(const DWORD *color) {
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)color);
}

/* 今の描く先が `wanted` か。 */
static void held(const char *name, const void *wanted) {
    void *got = UNTOUCHED;
    SLOT(CALL1, context, CONTEXT_GET_TARGET)(context, (DWORD)&got);
    line(name, (DWORD)(got == wanted));
    if (got != NULL && got != UNTOUCHED) {
        SLOT(CALL0, got, D3D9_RELEASE)(got);
    }
}

static void both(const char *name) {
    put(name);
    put("\r\n");
    texture_rows("  first", first, 4, 4, BGRA);
    texture_rows("  second", second, 4, 4, BGRA);
}

static void wiped(void) {
    aimed(left);
    begin(context);
    clear(black);
    line("wiped", end(context));
    aimed(right);
    begin(context);
    clear(black);
    line("wiped", end(context));
    aimed(left);
}

void entry(void) {
    static const DWORD properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 1, 0};
    void *device, *surface, *other;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dclipswap");
    device = device_new();
    context = context_new(device, 0);
    first = texture_new(4, 4, BGRA, 0, 0x28, 0);
    second = texture_new(4, 4, BGRA, 0, 0x28, 0);
    surface = surface_of(first);
    other = surface_of(second);
    left = shared("left", context, surface, properties);
    right = shared("right", context, other, properties);

    wiped();
    begin(context);
    push();
    aimed(right);
    held("swapped", right);
    held("kept", left);
    clear(red);
    pop();
    line("swap then pop", end(context));
    both("swap then pop");

    wiped();
    begin(context);
    push();
    aimed(left);
    held("same", left);
    clear(red);
    pop();
    clear(green);
    push();
    pop();
    line("same", end(context));
    both("same");

    wiped();
    begin(context);
    push();
    aimed(NULL);
    held("off", NULL);
    held("kept", left);
    pop();
    line("off then pop", end(context));
    both("off then pop");

    wiped();
    begin(context);
    push();
    aimed(right);
    clear(red);
    line("swap without pop", end(context));
    held("after", right);
    pop();
    both("swap without pop");

    wiped();
    begin(context);
    push();
    aimed(left);
    clear(red);
    pop();
    line("same cleared", end(context));
    both("same cleared");

    wiped();
    begin(context);
    push();
    aimed(right);
    aimed(left);
    clear(red);
    pop();
    line("there and back", end(context));
    both("there and back");

    wiped();
    begin(context);
    push();
    aimed(NULL);
    aimed(left);
    clear(red);
    pop();
    line("off and back", end(context));
    both("off and back");

    wiped();
    begin(context);
    push();
    aimed(right);
    push();
    clear(red);
    pop();
    clear(green);
    line("inner pair", end(context));
    both("inner pair");
    begin(context);
    clear(red);
    line("next frame", end(context));
    both("next frame");

    aimed(NULL);
    release_line("left.release", left);
    release_line("right.release", right);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, other, D3D9_RELEASE)(other);
    SLOT(CALL0, first, D3D9_RELEASE)(first);
    SLOT(CALL0, second, D3D9_RELEASE)(second);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2dclipswap");
    ExitProcess(42);
}
