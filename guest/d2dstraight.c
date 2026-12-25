/*
 * DXGI の面へ直に描く描画先 (CreateDxgiSurfaceRenderTarget) と文脈 (D2D1CreateDeviceContext) の縦断シナリオ。作り方の答えと状態を書く。
 */
#include "d2ddevice.h"

/* 塗りを一つ描いて、面の画素を書く。 */
static void painted(const char *name, void *target, void *texture, DWORD format) {
    static const DWORD back[4] = {0x3E800000u, HALF, 0x3F400000u, ONE};
    static const DWORD ink[4] = {ONE, HALF, ZERO, HALF};
    static const DWORD rect[4] = {ONE, ONE, FOUR, 0x40200000u};
    void *brush = UNTOUCHED;
    SLOT(CALL3, target, TARGET_CREATE_SOLID_COLOR_BRUSH)(target, (DWORD)ink, 0, (DWORD)&brush);
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)back);
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)rect, (DWORD)brush);
    line(name, end(target));
    texture_rows(name, texture, 16, 8, format);
    release_line("  brush.release", brush);
}

/* 面へ直に描く描画先と文脈の作り方。 */
static void straight(void) {
    static const DWORD properties[][7] = {
        {0, 0, 0, 0, 0, 0, 0}, {0, 0, PREMULTIPLIED, 0, 0, 0, 0}, {0, BGRA, PREMULTIPLIED, DOTS144, DOTS120, 0, 0},
        {0, 0, 3, 0, 0, 0, 0}, {0, 28, PREMULTIPLIED, 0, 0, 0, 0}, {1, 0, PREMULTIPLIED, 0, 0, 0, 0}, {2, 0, PREMULTIPLIED, 0, 0, 0, 0},
        {0, 0, PREMULTIPLIED, MINUS, MINUS, 0, 0}, {0, 0, PREMULTIPLIED, 0, 0, 2, 0}, {0, 0, PREMULTIPLIED, 0, 0, 0, 0xA000},
        {3, 0, PREMULTIPLIED, 0, 0, 0, 0}, {1, 0, 0, 0, 0, 0, 0}, {0, 0, 0, MINUS, MINUS, 0, 0}, {0, 0, PREMULTIPLIED, 0, 0, 1, 0},
        {0, 0, 0, 0, 0, 2, 0}, {0, 0, PREMULTIPLIED, 0, 0, 0, 0x9100}, {0, 0, PREMULTIPLIED, 0, 0, 0, 5}, {0, 0, 2, 0, 0, 0, 0},
        {0, 0, PREMULTIPLIED, DOTS96, 0, 0, 0}, {0, 0, PREMULTIPLIED, 0, 0, 4, 0},
        {0, 28, 0, 0, 0, 0, 0}, {0, 28, PREMULTIPLIED, MINUS, MINUS, 0, 0}, {0, 0, 0, 0, 0, 0, 5}, {0, 0, 0, 0, 0, 4, 0},
    };
    static const DWORD creation[][3] = {{0, 0, 0}, {1, 0, 0}, {0, 0, 1}};
    void *texture = texture_new(16, 8, BGRA, 0, 0x28, 0), *surface = surface_of(texture), *made;
    DWORD i, hr;
    for (i = 0; i < sizeof properties / sizeof properties[0]; i++) {
        made = UNTOUCHED;
        words("straight", properties[i], 7);
        hr = SLOT(CALL3, factory, FACTORY_CREATE_DXGI_SURFACE_RENDER_TARGET)(factory, (DWORD)surface, (DWORD)properties[i], (DWORD)&made);
        made_line("target", hr, &made);
        if (hr == 0) {
            structure("  format", made, TARGET_GET_PIXEL_FORMAT, 2);
            structure("  size", made, TARGET_GET_SIZE, 2);
            line("  refs", references(made));
            line("  surface.refs", references(surface));
            line("  factory.refs", references(factory));
            if (i == 1) {
                all_faces("target", made);
                context_state("  state", made);
                part("  device", made, CONTEXT_GET_DEVICE, NULL);
                line("  surface.drawable.refs", references(surface));
                painted("  draw", made, texture, BGRA);
            }
            if (i == 2) {
                context_state("  state", made);
                painted("  draw.dots", made, texture, BGRA);
            }
            release_line("  release", made);
        }
    }
    for (i = 0; i < 4; i++) {
        made = UNTOUCHED;
        line("direct", i);
        hr = D2D1CreateDeviceContext(surface, i == 3 ? NULL : creation[i], &made);
        made_line("context", hr, &made);
        if (hr == 0) {
            context_state("  state", made);
            line("  refs", references(made));
            line("  surface.refs", references(surface));
            part("  factory", made, TARGET_GET_FACTORY, factory);
            part("  device", made, CONTEXT_GET_DEVICE, NULL);
            if (i == 0) {
                painted("  draw", made, texture, BGRA);
            }
            release_line("  release", made);
        }
    }
    for (i = 0; i < 3; i++) {
        static const DWORD wrong[3][3] = {{2, 0, 0}, {0, 4, 0}, {0, 0, 4}};
        made = UNTOUCHED;
        line("direct.wrong", i);
        made_line("context", D2D1CreateDeviceContext(surface, wrong[i], &made), &made);
    }
    line("surface.left", references(surface));
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
}

/* 結び付けと形式の違う面への二つの作り方。 */
static void kinds(void) {
    static const DWORD kind[][2] = {{BGRA, 0x20}, {BGRA, 0x8}, {28, 0x28}, {88, 0x28}};
    static const DWORD properties[7] = {0, 0, PREMULTIPLIED, 0, 0, 0, 0};
    static const DWORD ignored[7] = {0, 0, 3, 0, 0, 0, 0};
    DWORD i, hr;
    for (i = 0; i < sizeof kind / sizeof kind[0]; i++) {
        void *texture = texture_new(16, 8, kind[i][0], 0, kind[i][1], 0), *surface = surface_of(texture), *made = UNTOUCHED;
        words("kind", kind[i], 2);
        hr = SLOT(CALL3, factory, FACTORY_CREATE_DXGI_SURFACE_RENDER_TARGET)(factory, (DWORD)surface, (DWORD)properties, (DWORD)&made);
        made_line("target", hr, &made);
        if (hr == 0) {
            structure("  format", made, TARGET_GET_PIXEL_FORMAT, 2);
            painted("  draw", made, texture, kind[i][0]);
            release_line("  release", made);
        }
        made = UNTOUCHED;
        hr = SLOT(CALL3, factory, FACTORY_CREATE_DXGI_SURFACE_RENDER_TARGET)(factory, (DWORD)surface, (DWORD)ignored, (DWORD)&made);
        made_line("ignored", hr, &made);
        if (hr == 0) {
            painted("  draw.ignored", made, texture, kind[i][0]);
            release_line("  release", made);
        }
        made = UNTOUCHED;
        hr = D2D1CreateDeviceContext(surface, NULL, &made);
        made_line("context", hr, &made);
        if (hr == 0) {
            structure("  format", made, TARGET_GET_PIXEL_FORMAT, 2);
            part("  target", made, CONTEXT_GET_TARGET, NULL);
            line("  surface.refs", references(surface));
            part("  factory", made, TARGET_GET_FACTORY, factory);
            part("  device", made, CONTEXT_GET_DEVICE, NULL);
            begin(made);
            line("  draw", end(made));
            release_line("  release", made);
        }
        SLOT(CALL0, surface, D3D9_RELEASE)(surface);
        SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    }
}

/* BGRA の旗の無い装置の面。 */
static void unsupported_device(void) {
    static const DWORD properties[7] = {0, 0, PREMULTIPLIED, 0, 0, 0, 0};
    void *texture, *surface, *made = UNTOUCHED, *kept_d3d = d3d, *kept_immediate = immediate, *kept_dxgi = dxgi;
    device_start(0);
    texture = texture_new(16, 8, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    made_line("plain.target", SLOT(CALL3, factory, FACTORY_CREATE_DXGI_SURFACE_RENDER_TARGET)(factory, (DWORD)surface, (DWORD)properties, (DWORD)&made), &made);
    made = UNTOUCHED;
    made_line("plain.context", D2D1CreateDeviceContext(surface, NULL, &made), &made);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    device_end();
    d3d = kept_d3d;
    immediate = kept_immediate;
    dxgi = kept_dxgi;
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dstraight");
    straight();
    kinds();
    unsupported_device();
    measure_end("d2dstraight");
    ExitProcess(42);
}
