/*
 * ID2D1DeviceContext::CreateBitmap1 の縦断シナリオ。選択肢・形式・透けの扱い・画素の元の組み合わせの答えと、
 * 作ったビットマップの状態と、面に写した画素を書く。
 */
#include "d2ddevice.h"

static void *device, *context;
static void *texture, *target;

#define DXGI_A8 65
#define DXGI_BGRX 88

static void made(DWORD options, DWORD format, DWORD alpha, DWORD data, DWORD dots, DWORD width, DWORD height) {
    static const DWORD pixels[8] = {0xFF102030u, 0x80402010u, 0x00FFFFFFu, 0xC0604020u, 0xFF0000FFu, 0xFF00FF00u, 0xFFFF0000u, 0x40404040u};
    static const DWORD black[4] = {ZERO, ZERO, ZERO, ONE};
    DWORD properties[6], got[6], hr;
    void *bitmap = UNTOUCHED, *surface = UNTOUCHED;
    properties[0] = format;
    properties[1] = alpha;
    properties[2] = dots;
    properties[3] = dots;
    properties[4] = options;
    properties[5] = 0;
    got[0] = options;
    got[1] = format;
    got[2] = alpha;
    got[3] = data;
    got[4] = width;
    got[5] = height;
    words("asked", got, 6);
    words("  dots", &properties[2], 1);
    hr = SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, width, height, data ? (DWORD)pixels : 0, data ? 16 : 0, (DWORD)properties, (DWORD)&bitmap);
    made_line("  made", hr, &bitmap);
    if (hr != 0) {
        return;
    }
    bitmap_state("  state", bitmap);
    if ((options & 1) != 0) {
        hr = SLOT(CALL1, bitmap, BITMAP1_GET_SURFACE)(bitmap, (DWORD)&surface);
        made_line("  surface", hr, &surface);
        if (hr == 0) {
            release_line("  surface.release", surface);
        }
    }
    if ((options & 2) == 0 && format != DXGI_A8 && format != DXGI_BGRX && width == 4 && height == 2) {
        SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)target);
        begin(context);
        SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)black);
        if (data) {
            SLOT(CALL5, context, TARGET_DRAW_BITMAP)(context, (DWORD)bitmap, 0, ONE, 0, 0);
        }
        line("  draw", end(context));
        texture_rows("  drawn", texture, 8, 4, BGRA);
        SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, 0);
    }
    release_line("  release", bitmap);
}

static void every(void) {
    static const DWORD options[] = {0, 1, 2, 8, 0x40};
    static const DWORD formats[][2] = {{87, 1}, {87, 3}, {87, 2}, {87, 0}, {28, 1}, {28, 3}, {88, 3}, {65, 1}, {0, 0}, {0, 1}};
    DWORD o, f;
    for (o = 0; o < sizeof options / sizeof options[0]; o++) {
        made(options[o], 87, 1, 0, 0, 4, 2);
        if (options[o] != 1) {
            made(options[o], 87, 1, 1, 0, 4, 2);
        }
    }
    for (f = 0; f < sizeof formats / sizeof formats[0]; f++) {
        made(0, formats[f][0], formats[f][1], 1, 0, 4, 2);
    }
    made(0, 87, 1, 1, DOTS144, 4, 2);
    made(1, 87, 1, 0, DOTS144, 4, 2);
    made(0, 87, 1, 0, 0, 0, 0);
}

void entry(void) {
    static const DWORD properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 1, 0};
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dmake1");
    device = device_new();
    context = context_new(device, 0);
    texture = texture_new(8, 4, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    target = shared("target", context, surface, properties);
    every();
    release_line("target.release", target);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2dmake1");
    ExitProcess(42);
}
