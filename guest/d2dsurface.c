/*
 * DXGI の面から作る Direct2D のビットマップの縦断シナリオ。面の形式・結び付けと、記述の値の組み合わせの答えを書く。
 */
#include "d2ddevice.h"

static void surfaces(void *context) {
    static const DWORD binds[] = {0x20, 0x8, 0x28};
    static const DWORD formats[] = {87, 88, 28, 91, 2, 10, 61, 65};
    static const DWORD dots[][2] = {{0, 0}, {DOTS144, DOTS120}, {ZERO, DOTS96}, {MINUS, MINUS}, {NAN, NAN}};
    DWORD properties[6], b, f, i;
    void *texture, *surface, *bitmap;
    for (b = 0; b < 3; b++) {
        for (f = 0; f < sizeof formats / sizeof formats[0]; f++) {
            texture = texture_new(16, 8, formats[f], 0, binds[b], 0);
            if (texture == NULL) {
                continue;
            }
            surface = surface_of(texture);
            put("surface ");
            put_hex(binds[b]);
            line("", formats[f]);
            bitmap = shared("default", context, surface, NULL);
            if (bitmap != NULL) {
                bitmap_state("default.state", bitmap);
                line("default.surface.refs", references(surface));
                part("default.surface", bitmap, BITMAP1_GET_SURFACE, surface);
                release_line("default.release", bitmap);
            }
            for (i = 0; i < 20; i++) {
                properties[0] = i < 10 ? 0 : formats[f];
                properties[1] = i / 5 % 2 == 0 ? PREMULTIPLIED : 3;
                properties[2] = 0;
                properties[3] = 0;
                properties[4] = i % 5;
                properties[5] = 0;
                words("properties", properties, 5);
                bitmap = shared("made", context, surface, properties);
                if (bitmap != NULL) {
                    release_line("made.release", bitmap);
                }
            }
            SLOT(CALL0, surface, D3D9_RELEASE)(surface);
            SLOT(CALL0, texture, D3D9_RELEASE)(texture);
        }
    }
    texture = texture_new(16, 8, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    for (i = 0; i < sizeof dots / sizeof dots[0]; i++) {
        properties[0] = BGRA;
        properties[1] = PREMULTIPLIED;
        properties[2] = dots[i][0];
        properties[3] = dots[i][1];
        properties[4] = 1;
        properties[5] = 0;
        words("dots", dots[i], 2);
        bitmap = shared("made", context, surface, properties);
        if (bitmap != NULL) {
            bitmap_state("made.state", bitmap);
            release_line("made.release", bitmap);
        }
    }
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
}

/* 記述の形式を面に任せたビットマップと、透けを無いことにしたビットマップの状態。 */
static void left_out(void *context) {
    static const DWORD made[][3] = {{BGRA, 0, PREMULTIPLIED}, {88, 0, 3}, {88, 88, 3}};
    DWORD properties[6], i;
    void *texture, *surface, *bitmap;
    for (i = 0; i < sizeof made / sizeof made[0]; i++) {
        texture = texture_new(16, 8, made[i][0], 0, 0x8, 0);
        surface = surface_of(texture);
        properties[0] = made[i][1];
        properties[1] = made[i][2];
        properties[2] = 0;
        properties[3] = 0;
        properties[4] = 0;
        properties[5] = 0;
        words("left out", made[i], 3);
        bitmap = shared("made", context, surface, properties);
        if (bitmap != NULL) {
            bitmap_state("made.state", bitmap);
            line("surface.refs", references(surface));
            release_line("made.release", bitmap);
            line("surface.left", references(surface));
        }
        SLOT(CALL0, surface, D3D9_RELEASE)(surface);
        SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    }
}

void entry(void) {
    void *device, *context;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dsurface");
    device = device_new();
    context = context_new(device, 0);
    surfaces(context);
    left_out(context);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2dsurface");
    ExitProcess(42);
}
