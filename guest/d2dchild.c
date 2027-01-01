/*
 * 装置の文脈から作る合わせた描画先の縦断シナリオ。描く先の無い文脈、面のビットマップに描く文脈、点の数を変えた文脈で、
 * 大きさと形式の指定の答えと、作った描画先の状態と、描いた画素を面に写した値を書く。
 */
#include "d2ddevice.h"

static void child_state(const char *name, void *child) {
    void *bitmap = UNTOUCHED;
    DWORD got[8];
    put(name);
    put("\r\n");
    structure("  format", child, TARGET_GET_PIXEL_FORMAT, 2);
    structure("  size", child, TARGET_GET_SIZE, 2);
    structure("  pixels", child, TARGET_GET_PIXEL_SIZE, 2);
    fill(got, 8);
    SLOT(CALL2, child, TARGET_GET_DPI)(child, (DWORD)&got[0], (DWORD)&got[1]);
    words("  dpi", got, 3);
    line("  largest", SLOT(CALL0, child, TARGET_GET_MAXIMUM_BITMAP_SIZE)(child));
    line("  antialias", SLOT(CALL0, child, TARGET_GET_ANTIALIAS_MODE)(child));
    line("  text antialias", SLOT(CALL0, child, TARGET_GET_TEXT_ANTIALIAS_MODE)(child));
    SLOT(CALL1, child, TARGET_GET_BITMAP)(child, (DWORD)&bitmap);
    line("  bitmap.got", kind_of(bitmap));
    if (kind_of(bitmap) == 1) {
        bitmap_state("  bitmap", bitmap);
        release_line("  bitmap.release", bitmap);
    }
}

static void made_from(const char *name, void *context, const DWORD *size, const DWORD *pixels, const DWORD *format, DWORD options) {
    void *child = UNTOUCHED;
    DWORD hr = SLOT(CALL5, context, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(context, (DWORD)size, (DWORD)pixels, (DWORD)format, options, (DWORD)&child);
    made_line(name, hr, &child);
    if (hr == 0) {
        line("  context.refs", references(context));
        child_state("  state", child);
        line("  release", SLOT(CALL0, child, D3D9_RELEASE)(child));
    }
}

static void every(void *context) {
    static const DWORD size[2] = {TEN, FOUR}, pixels[2] = {6, 3}, other[2] = {0, 0};
    static const DWORD straight[2] = {28, PREMULTIPLIED}, alpha_only[2] = {65, 0}, ignored[2] = {0, 3};
    made_from("plain", context, NULL, NULL, NULL, 0);
    made_from("sized", context, size, NULL, NULL, 0);
    made_from("pixels", context, NULL, pixels, NULL, 0);
    made_from("both", context, size, pixels, NULL, 0);
    made_from("empty", context, NULL, other, NULL, 0);
    made_from("rgba", context, size, NULL, straight, 0);
    made_from("alpha", context, size, NULL, alpha_only, 0);
    made_from("ignored", context, size, NULL, ignored, 0);
    made_from("gdi", context, size, NULL, NULL, 1);
    made_from("unknown", context, size, NULL, NULL, 2);
}

/* 合わせた描画先に描いた画素を、文脈が面に写す。 */
static void drawn(void *context, void *texture) {
    static const DWORD black[4] = {ZERO, ZERO, ZERO, ONE}, ink[4] = {ONE, HALF, ZERO, HALF};
    static const DWORD rect[4] = {ONE, ONE, FOUR, 0x40200000u}, size[2] = {0x41000000u, FOUR};
    void *child = UNTOUCHED, *brush = UNTOUCHED, *bitmap = UNTOUCHED;
    if (SLOT(CALL5, context, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(context, (DWORD)size, 0, 0, 0, (DWORD)&child) != 0) {
        return;
    }
    SLOT(CALL3, child, TARGET_CREATE_SOLID_COLOR_BRUSH)(child, (DWORD)ink, 0, (DWORD)&brush);
    begin(child);
    SLOT(CALL2, child, TARGET_FILL_RECTANGLE)(child, (DWORD)rect, (DWORD)brush);
    line("child.draw", end(child));
    SLOT(CALL1, child, TARGET_GET_BITMAP)(child, (DWORD)&bitmap);
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)black);
    SLOT(CALL5, context, TARGET_DRAW_BITMAP)(context, (DWORD)bitmap, 0, ONE, 0, 0);
    line("context.draw", end(context));
    texture_rows("context", texture, 16, 8, BGRA);
    release_line("child.bitmap.release", bitmap);
    release_line("child.brush.release", brush);
    release_line("child.release", child);
}

/* DC の描画先と、その合わせた描画先のビットマップの選択肢。 */
static void from_dc(void) {
    static const DWORD properties[7] = {0, BGRA, PREMULTIPLIED, 0, 0, 0, 0}, size[2] = {0x41000000u, FOUR};
    static const DWORD pixels[2] = {4, 4}, bitmap_properties[4] = {BGRA, PREMULTIPLIED, 0, 0};
    void *target = UNTOUCHED, *bitmap = UNTOUCHED;
    DWORD hr = SLOT(CALL2, factory, FACTORY_CREATE_DC_RENDER_TARGET)(factory, (DWORD)properties, (DWORD)&target);
    line("dc.made", hr);
    if (hr != 0) {
        return;
    }
    made_from("dc.plain", target, NULL, NULL, NULL, 0);
    made_from("dc.sized", target, size, NULL, NULL, 0);
    made_from("dc.gdi", target, size, NULL, NULL, 1);
    hr = SLOT(CALL6, target, TARGET_CREATE_BITMAP)(target, pixels[0], pixels[1], 0, 0, (DWORD)bitmap_properties, (DWORD)&bitmap);
    if (hr == 0) {
        line("dc.bitmap.options", SLOT(CALL0, bitmap, BITMAP1_GET_OPTIONS)(bitmap));
        release_line("dc.bitmap.release", bitmap);
    }
    release_line("dc.release", target);
}

void entry(void) {
    static const DWORD dots[] = {DOTS96, DOTS144};
    DWORD properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 1, 0}, i;
    void *device, *context, *texture, *surface, *bitmap;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dchild");
    device = device_new();
    context = context_new(device, 0);
    every(context);
    from_dc();
    texture = texture_new(16, 8, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    for (i = 0; i < 2; i++) {
        properties[2] = dots[i];
        properties[3] = dots[i];
        bitmap = shared("target", context, surface, properties);
        SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)bitmap);
        SLOT(CALL2, context, TARGET_SET_DPI)(context, dots[i], dots[i]);
        context_state("context", context);
        every(context);
        drawn(context, texture);
        SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, 0);
        release_line("target.release", bitmap);
    }
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2dchild");
    ExitProcess(42);
}
