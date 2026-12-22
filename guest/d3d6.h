/*
 * Direct3D 5 (IDirect3D2) と 6 (IDirect3D3) のソフトウェアの装置を測る検査 (d3d6view.c・d3d6state.c・d3d6draw.c) の共通の部品。
 * 面はどれもシステムメモリに置くので、表示装置には触れない。
 */
#ifndef SAKE_GUEST_D3D6_H
#define SAKE_GUEST_D3D6_H

#include "ddpix.h"

typedef HRESULT(WINAPI *ONE)(void *self, void *a);
typedef HRESULT(WINAPI *TWO)(void *self, DWORD a, void *b);
typedef HRESULT(WINAPI *THREE)(void *self, void *a, void *b, DWORD c);
typedef HRESULT(WINAPI *DEVICE5)(void *self, const GUID *guid, void *target, void **device);
typedef HRESULT(WINAPI *DEVICE6)(void *self, const GUID *guid, void *target, void **device, void *outer);
typedef HRESULT(WINAPI *DRAW)(void *self, DWORD kind, DWORD form, const void *vertices, DWORD count, DWORD flags);
typedef HRESULT(WINAPI *CLEAR)(void *self, DWORD count, const LONG *rects, DWORD flags);
typedef HRESULT(WINAPI *CLEAR2)(void *self, DWORD count, const LONG *rects, DWORD flags, DWORD color, float z, DWORD stencil);

static const GUID SOFT_RGB = {0xa4665c60u, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const struct form SOFT_COLOR = IS_RGB32;

/* 装置の関数の番号は、IDirect3DDevice2 と IDirect3DDevice3 で違う。 */
struct places {
    const char *name;
    DWORD root;
    DWORD add;
    DWORD delete;
    DWORD next;
    DWORD begin;
    DWORD end;
    DWORD owner;
    DWORD set_current;
    DWORD get_current;
    DWORD target;
    DWORD get_state;
    DWORD set_state;
    DWORD get_light;
    DWORD set_light;
    DWORD set_transform;
    DWORD draw;
};

static const struct places PLACES[2] = {
    {"v2", 3, 6, 7, 8, 10, 11, 12, 13, 14, 16, 22, 23, 24, 25, 26, 29},
    {"v3", 1, 5, 6, 7, 9, 10, 11, 12, 13, 15, 21, 22, 23, 24, 25, 28},
};

static const struct places *at;
static void *root3d;
static void *target;
static void *device;

__attribute__((unused)) static DWORD bits_of(float value) {
    union {
        float value;
        DWORD bits;
    } both;
    both.value = value;
    return both.bits;
}

/* 版 `PLACES[version]` の入口と、`side` 四方の描画先の RGB Emulation の装置。 */
static void open_version(DWORD version, DWORD side) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 0, 0, 0, {PLAIN | SYSTEM | 0x2000, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    HRESULT hr;
    DWORD i;
    at = &PLACES[version];
    for (i = 0; i < 7; i++) {
        wanted.format[i] = SOFT_COLOR.format[i];
    }
    wanted.width = wanted.height = side;
    hr = ((CALL3)SLOT(dd[at->root], 0))(dd[at->root], &D3DS[version + 1].iid, &root3d);
    if (hr == 0) {
        hr = make(at->root, &wanted, &target);
    }
    if (hr == 0) {
        hr = version == 0 ? ((DEVICE5)SLOT(root3d, 8))(root3d, &SOFT_RGB, target, &device) : ((DEVICE6)SLOT(root3d, 8))(root3d, &SOFT_RGB, target, &device, NULL);
    }
    if (hr != 0) {
        word("open", (DWORD)hr);
        ExitProcess(1);
    }
}

static void close_version(void) {
    word("device", release(device));
    word("target", release(target));
    word("root", release(root3d));
    put("\r\n");
}

__attribute__((unused)) static void say(const char *name, HRESULT hr) {
    put("  ");
    put(name);
    word("hr", (DWORD)hr);
}

__attribute__((unused)) static void words(const DWORD *from, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(from[i]);
    }
}

#endif
