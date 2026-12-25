/*
 * Direct3D 5・6 で描いた画素を書き出す検査 (d3d6draw.c・d3d6text.c・d3d6flow.c・d3d6odd.c) の共通の部品。
 */
#ifndef SAKE_GUEST_D3D6PIX_H
#define SAKE_GUEST_D3D6PIX_H

#include "d3d6.h"

#ifndef SIDE
#define SIDE 16
#endif
#define EMPTY 0x00123456u

static void *view;
__attribute__((unused)) static void *material;
__attribute__((unused)) static void *light;

/* 描画先を EMPTY で塗る。 */
__attribute__((unused)) static void wipe(void) {
    BYTE *pixels = open_pixels(target);
    DWORD x;
    DWORD y;
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x++) {
            store(pixels + y * got[4] + x * 4, 4, EMPTY);
        }
    }
    close_pixels(target);
}

/* 描画先の、EMPTY と違う画素。 */
__attribute__((unused)) static void dump(void) {
    const BYTE *pixels = open_pixels(target);
    DWORD x;
    DWORD y;
    for (y = 0; y < SIDE; y++) {
        DWORD any = 0;
        for (x = 0; x < SIDE; x++) {
            DWORD value = load(pixels + y * got[4] + x * 4, 4);
            if (value == EMPTY) {
                if (any != 0) {
                    put(".");
                }
                continue;
            }
            if (any == 0) {
                put(" ");
                digits(y);
                put("+");
                digits(x);
                put(":");
                any = 1;
            }
            digits(value >> 24);
            digits(value >> 16 & 0xff);
            digits(value >> 8 & 0xff);
            digits(value & 0xff);
            put(",");
        }
    }
    close_pixels(target);
    put("\r\n");
}

/* 描画先いっぱいのビューポートを一つ作って選ぶ。 */
__attribute__((unused)) static void open_view(void) {
    static const DWORD BOX[11] = {44, 0, 0, SIDE, SIDE, 0xbf800000u, 0x3f800000u, 0x40000000u, 0x40000000u, 0, 0x3f800000u};
    ROOT(create_viewport)(root3d, &view, NULL);
    DEVICE(add_viewport)(device, view);
    VIEW(view, set_viewport2)(view, BOX);
    DEVICE(set_current_viewport)(device, view);
}

/* 場面を一つ、配列の頂点で描いて書き出す。 */
__attribute__((unused)) static void scene(const char *name, DWORD kind, DWORD form, const void *vertices, DWORD count, DWORD flags) {
    HRESULT hr;
    wipe();
    DEVICE(begin_scene)(device);
    hr = DEVICE(draw_primitive)(device, kind, form, vertices, count, flags);
    DEVICE(end_scene)(device);
    say(name, hr);
    dump();
}

struct placed {
    float at[4];
    DWORD color;
    DWORD specular;
    float uv[2];
};

struct colored {
    float at[3];
    DWORD zero;
    DWORD color;
    DWORD specular;
    float uv[2];
};

#endif
