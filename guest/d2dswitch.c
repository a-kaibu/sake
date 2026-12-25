/*
 * Direct2D の文脈の描く先の付け替えの縦断シナリオ。参照の数、状態、面に描いた画素を書く。
 */
#include "d2ddevice.h"

/* 描く先の付け替えと、参照の数、描いた画素。 */
static void targets(void *device, void *context) {
    static const DWORD properties[6] = {BGRA, PREMULTIPLIED, DOTS144, DOTS144, 1, 0};
    static const DWORD plain[6] = {BGRA, PREMULTIPLIED, 0, 0, 0, 0};
    static const DWORD back[4] = {0x3E800000u, HALF, 0x3F400000u, ONE};
    static const DWORD ink[4] = {ONE, HALF, ZERO, HALF};
    static const DWORD rect[4] = {ONE, ONE, FOUR, 0x40200000u};
    void *texture = texture_new(16, 8, BGRA, 0, 0x28, 0), *surface = surface_of(texture);
    void *bitmap = shared("target", context, surface, properties), *second = shared("second", context, surface, properties);
    void *other = shared("plain", context, surface, plain), *brush = UNTOUCHED;
    DWORD size[2] = {4, 4};
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)bitmap);
    line("set.bitmap.refs", references(bitmap));
    line("set.context.refs", references(context));
    part("set.target", context, CONTEXT_GET_TARGET, bitmap);
    context_state("set.state", context);
    SLOT(CALL3, context, TARGET_CREATE_SOLID_COLOR_BRUSH)(context, (DWORD)ink, 0, (DWORD)&brush);
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)back);
    SLOT(CALL2, context, TARGET_FILL_RECTANGLE)(context, (DWORD)rect, (DWORD)brush);
    line("draw", end(context));
    texture_rows("draw", texture, 16, 8, BGRA);
    SLOT(CALL2, context, TARGET_SET_DPI)(context, DOTS96, DOTS96);
    begin(context);
    SLOT(CALL2, context, TARGET_FILL_RECTANGLE)(context, (DWORD)rect, (DWORD)brush);
    line("dots", end(context));
    texture_rows("dots", texture, 16, 8, BGRA);
    /* 描く間の付け替え。 */
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)ink);
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)second);
    SLOT(CALL2, context, TARGET_FILL_RECTANGLE)(context, (DWORD)rect, (DWORD)brush);
    line("swap", end(context));
    texture_rows("swap", texture, 16, 8, BGRA);
    context_state("swap.state", context);
    /* 描く先にできないビットマップ。 */
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)other);
    part("other.target", context, CONTEXT_GET_TARGET, other);
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)back);
    line("other", end(context));
    begin(context);
    line("other.again", end(context));
    /* 自分に描く。 */
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)bitmap);
    begin(context);
    SLOT(CALL5, context, TARGET_DRAW_BITMAP)(context, (DWORD)bitmap, 0, ONE, 0, 0);
    line("itself", end(context));
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, 0);
    part("none.target", context, CONTEXT_GET_TARGET, NULL);
    context_state("none.state", context);
    line("none.bitmap.refs", references(bitmap));
    /* 文脈の作るビットマップ。 */
    {
        void *made = UNTOUCHED;
        DWORD hr = SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, size[0], size[1], 0, 0, (DWORD)properties, (DWORD)&made);
        made_line("own", hr, &made);
        if (hr == 0) {
            bitmap_state("own.state", made);
            part("own.surface", made, BITMAP1_GET_SURFACE, NULL);
            release_line("own.release", made);
        }
    }
    line("device.refs", references(device));
    release_line("brush.release", brush);
    release_line("other.release", other);
    release_line("second.release", second);
    release_line("bitmap.release", bitmap);
    line("surface.refs", references(surface));
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
}

void entry(void) {
    void *device, *context;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dswitch");
    device = device_new();
    context = context_new(device, 0);
    targets(device, context);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2dswitch");
    ExitProcess(42);
}
