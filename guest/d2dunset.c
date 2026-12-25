/*
 * 描く先の無い文脈 (ID2D1DeviceContext) に描く方法ごとの答えと、ウィンドウの描画先を ID2D1DeviceContext で見た答えの縦断シナリオ。
 */
#include "d2ddevice.h"

static const DWORD ink[4] = {ONE, HALF, ZERO, ONE};
static const DWORD rect[4] = {ONE, ONE, FOUR, FOUR};

static inline void tagged(void *context, DWORD first) {
    SLOT(CALL4, context, TARGET_SET_TAGS)(context, first, 0, first + 1, 0);
}

/* 覚えた誤りと印。 */
static void flushed(const char *name, void *context) {
    DWORD tags[5];
    fill(tags, 5);
    line(name, SLOT(CALL2, context, TARGET_FLUSH)(context, (DWORD)&tags[0], (DWORD)&tags[2]));
    words("  tags", tags, 5);
}

/* 描く先の無い文脈で描く方法。 */
static void drawing(void *context, void *brush, void *foreign, void *bitmap) {
    tagged(context, 1);
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)ink);
    tagged(context, 3);
    flushed("clear", context);
    line("clear.end", end(context));
    begin(context);
    SLOT(CALL2, context, TARGET_FILL_RECTANGLE)(context, (DWORD)rect, (DWORD)brush);
    line("fill", end(context));
    begin(context);
    SLOT(CALL2, context, TARGET_FILL_RECTANGLE)(context, (DWORD)rect, (DWORD)foreign);
    line("fill.foreign", end(context));
    begin(context);
    SLOT(CALL4, context, TARGET_DRAW_RECTANGLE)(context, (DWORD)rect, (DWORD)brush, ONE, 0);
    line("draw", end(context));
    begin(context);
    SLOT(CALL5, context, TARGET_DRAW_BITMAP)(context, (DWORD)bitmap, 0, ONE, 0, 0);
    line("bitmap", end(context));
    begin(context);
    SLOT(CALL5, context, TARGET_DRAW_BITMAP)(context, (DWORD)bitmap, 0, ONE, 9, 0);
    line("bitmap.sampling", end(context));
    begin(context);
    SLOT(CALL2, context, TARGET_PUSH_AXIS_ALIGNED_CLIP)(context, (DWORD)rect, 0);
    line("push", end(context));
    begin(context);
    SLOT(CALL2, context, TARGET_PUSH_AXIS_ALIGNED_CLIP)(context, (DWORD)rect, 0);
    SLOT(CALL0, context, TARGET_POP_AXIS_ALIGNED_CLIP)(context);
    line("push.pop", end(context));
    begin(context);
    SLOT(CALL0, context, TARGET_POP_AXIS_ALIGNED_CLIP)(context);
    line("pop", end(context));
    begin(context);
    flushed("empty", context);
    line("empty.end", end(context));
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)ink);
    flushed("outside", context);
}

/* 描く先の無い文脈から写すことと、合わせた描画先を作ること。 */
static void copied(void *context, void *bitmap) {
    static const DWORD size[2] = {FOUR, FOUR}, format[2] = {BGRA, PREMULTIPLIED};
    void *made = UNTOUCHED;
    line("copy", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_RENDER_TARGET)(bitmap, 0, (DWORD)context, 0));
    begin(context);
    line("copy.drawing", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_RENDER_TARGET)(bitmap, 0, (DWORD)context, 0));
    line("copy.end", end(context));
    made_line("child", SLOT(CALL5, context, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(context, 0, 0, 0, 0, (DWORD)&made), &made);
    if (kind_of(made) == 1) {
        structure("child.pixels", made, TARGET_GET_PIXEL_SIZE, 2);
        structure("child.format", made, TARGET_GET_PIXEL_FORMAT, 2);
        release_line("child.release", made);
    }
    made = UNTOUCHED;
    made_line("child.size", SLOT(CALL5, context, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(context, (DWORD)size, 0, 0, 0, (DWORD)&made), &made);
    if (kind_of(made) == 1) {
        structure("child.size.pixels", made, TARGET_GET_PIXEL_SIZE, 2);
        structure("child.size.format", made, TARGET_GET_PIXEL_FORMAT, 2);
        release_line("child.size.release", made);
    }
    made = UNTOUCHED;
    made_line("child.format", SLOT(CALL5, context, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(context, (DWORD)size, 0, (DWORD)format, 0, (DWORD)&made), &made);
    if (kind_of(made) == 1) {
        structure("child.format.pixels", made, TARGET_GET_PIXEL_SIZE, 2);
        structure("child.format.format", made, TARGET_GET_PIXEL_FORMAT, 2);
        release_line("child.format.release", made);
    }
}

/* 描画先 `target` を ID2D1DeviceContext で見たときの状態。 */
static void seen(const char *name, void *target) {
    static const DWORD iid[4] = {0xE8F7FE7Au, 0x466D191Cu, 0x569795ADu, 0x98A9BD78u};
    void *context = UNTOUCHED, *device = UNTOUCHED;
    DWORD i;
    put(name);
    line(" context", SLOT(CALL2, target, D3D9_QUERY_INTERFACE)(target, (DWORD)iid, (DWORD)&context));
    context_state("state", context);
    line("refs", references(target));
    SLOT(CALL1, context, CONTEXT_GET_DEVICE)(context, (DWORD)&device);
    line("device", kind_of(device));
    if (kind_of(device) == 1) {
        release_line("device.refs", device);
    }
    for (i = 0; i < 6; i++) {
        SLOT(CALL1, context, CONTEXT_SET_PRIMITIVE_BLEND)(context, i);
        line("blend", SLOT(CALL0, context, CONTEXT_GET_PRIMITIVE_BLEND)(context));
    }
    for (i = 0; i < 3; i++) {
        SLOT(CALL1, context, CONTEXT_SET_UNIT_MODE)(context, i);
        line("unit", SLOT(CALL0, context, CONTEXT_GET_UNIT_MODE)(context));
    }
    for (i = 0; i < sizeof device_faces / sizeof device_faces[0]; i++) {
        face(name, target, device_faces[i].name, device_faces[i].iid);
    }
    SLOT(CALL0, context, D3D9_RELEASE)(context);
}

void entry(void) {
    static const DWORD plain[4] = {BGRA, PREMULTIPLIED, 0, 0};
    void *device, *other, *context, *beside, *brush = UNTOUCHED, *foreign = UNTOUCHED, *bitmap = UNTOUCHED, *target, *child = UNTOUCHED;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target_start("d2dunset");
    device_start(BGRA_SUPPORT);
    device = device_new();
    other = device_new();
    context = context_new(device, 0);
    beside = context_new(other, 0);
    SLOT(CALL3, context, TARGET_CREATE_SOLID_COLOR_BRUSH)(context, (DWORD)ink, 0, (DWORD)&brush);
    SLOT(CALL3, beside, TARGET_CREATE_SOLID_COLOR_BRUSH)(beside, (DWORD)ink, 0, (DWORD)&foreign);
    line("made", SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, 4, 4, 0, 0, (DWORD)plain, (DWORD)&bitmap));
    drawing(context, brush, foreign, bitmap);
    copied(context, bitmap);
    release_line("bitmap.release", bitmap);
    release_line("foreign.release", foreign);
    release_line("brush.release", brush);
    release_line("beside.release", beside);
    release_line("context.release", context);
    release_line("other.release", other);
    release_line("device.release", device);
    target = target_new();
    seen("window", target);
    SLOT(CALL5, target, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(target, 0, 0, 0, 0, (DWORD)&child);
    seen("child", child);
    release_line("child.release", child);
    release_line("target.release", target);
    device_end();
    target_end("d2dunset");
    ExitProcess(42);
}
