/*
 * Direct3D 7 のソフトウェアの装置 (RGB Emulation か MMX Emulation) が描く画素を測る検査 の共通の部品。
 * 面はどれもシステムメモリに置くので、表示装置には触れない。
 */
#ifndef SAKE_GUEST_D3D7SOFT_H
#define SAKE_GUEST_D3D7SOFT_H

#include "ddpix.h"

typedef HRESULT(WINAPI *CREATE_DEVICE)(void *self, const GUID *guid, void *target, void **device);
typedef HRESULT(WINAPI *CLEAR)(void *self, DWORD count, const LONG *rects, DWORD flags, DWORD color, float z, DWORD stencil);
typedef HRESULT(WINAPI *DRAW)(void *self, DWORD kind, DWORD fvf, const void *vertices, DWORD count, DWORD flags);
typedef HRESULT(WINAPI *SET)(void *self, DWORD state, DWORD value);
typedef HRESULT(WINAPI *STAGE)(void *self, DWORD stage, DWORD state, DWORD value);

static const GUID SOFT_ROOT = {0xf5049e77u, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID SOFT_RGB = {0xa4665c60u, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID SOFT_MMX = {0x881949a1u, 0xd6f3, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}};
/* 作る装置。 */
static const GUID *soft_kind = &SOFT_RGB;
static const struct form SOFT_COLOR = IS_RGB32;

#define LINES 2
#define TRIANGLES 4
#define EMPTY 0x00123456u

/* D3DFVF_TLVERTEX。 */
struct corner {
    float x;
    float y;
    float z;
    float rhw;
    DWORD diffuse;
    DWORD specular;
    float u;
    float v;
};

static void *soft_root;
static void *soft_target;
static void *soft_depth;
static void *soft_device;

static void set(DWORD state, DWORD value) {
    ((SET)SLOT(soft_device, 20))(soft_device, state, value);
}

/* `side` 四方の描画先の装置。`deep` は深度の面のビットの数で、0 なら付けない。 */
static void soft_open(DWORD side, DWORD deep) {
    struct form form = {"z", {0x400, 0, 0, 0, 0, 0, 0}};
    HRESULT hr;
    form.format[2] = deep;
    form.format[4] = deep == 32 ? 0xffffffffu : 0xffffu;
    soft_target = made(&SOFT_COLOR, PLAIN | SYSTEM | 0x2000, side, side);
    if (deep != 0) {
        soft_depth = made(&form, ZBUFFER | SYSTEM, side, side);
        ((CALL2)SLOT(soft_target, 3))(soft_target, soft_depth);
    }
    hr = ((CREATE_DEVICE)SLOT(soft_root, 4))(soft_root, soft_kind, soft_target, &soft_device);
    if (hr != 0) {
        word("device", (DWORD)hr);
        ExitProcess(1);
    }
    set(22, 1);
    set(23, 8);
}

static void soft_close(void) {
    release(soft_device);
    if (soft_depth != NULL) {
        ((CALL3)SLOT(soft_target, 8))(soft_target, 0, soft_depth);
        release(soft_depth);
        soft_depth = NULL;
    }
    release(soft_target);
}

static void soft_begin(void) {
    open_all(EX);
    if (((HRESULT(WINAPI *)(void *, const GUID *, void **))SLOT(dd[0], 0))(dd[0], &SOFT_ROOT, &soft_root) != 0) {
        put("no Direct3D 7\r\n");
        ExitProcess(1);
    }
}

static void soft_end(void) {
    release(soft_root);
    end_all();
}

/* 描画先を EMPTY、深度を 1 で塗ってから描く。 */
__attribute__((unused)) static HRESULT soft_draw(DWORD kind, const struct corner *corners, DWORD count) {
    HRESULT hr;
    ((CLEAR)SLOT(soft_device, 10))(soft_device, 0, NULL, soft_depth != NULL ? 3 : 1, EMPTY, 1.0f, 0);
    ((CALL1)SLOT(soft_device, 5))(soft_device);
    hr = ((DRAW)SLOT(soft_device, 25))(soft_device, kind, 0x1c4, corners, count, 0);
    ((CALL1)SLOT(soft_device, 6))(soft_device);
    return hr;
}

/* 面の、`empty` と違う画素。行ごとに、番号と、初めの列からの値の並び。間の空いた画素は「.」。 */
static void soft_dump(void *surface, DWORD side, DWORD bytes, DWORD empty) {
    const BYTE *pixels = open_pixels(surface);
    DWORD x;
    DWORD y;
    DWORD i;
    for (y = 0; y < side; y++) {
        const BYTE *row = pixels + y * got[4];
        DWORD first = side;
        DWORD last = 0;
        for (x = 0; x < side; x++) {
            if (load(row + x * bytes, bytes) != empty) {
                first = first == side ? x : first;
                last = x;
            }
        }
        if (first == side) {
            continue;
        }
        put(" ");
        digits(y);
        put("+");
        digits(first);
        put(":");
        for (x = first; x <= last; x++) {
            DWORD value = load(row + x * bytes, bytes);
            put(x == first ? "" : ",");
            if (value == empty) {
                put(".");
                continue;
            }
            for (i = bytes; i-- > 0;) {
                if (i < 3 || (value >> 24) != 0) {
                    digits(value >> (8 * i) & 0xff);
                }
            }
        }
    }
    close_pixels(surface);
}

#endif
