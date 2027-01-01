/*
 * Direct3D 5 (IDirect3D2) と 6 (IDirect3D3) のソフトウェアの装置を測る検査 (d3d6view.c・d3d6state.c・d3d6draw.c) の共通の部品。
 * 面はどれもシステムメモリに置くので、表示装置には触れない。
 */
#ifndef SAKE_GUEST_D3D6_H
#define SAKE_GUEST_D3D6_H

#include "ddpix.h"
#include "d3dim.h"

static const GUID SOFT_RGB = {0xa4665c60u, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const struct form SOFT_COLOR = IS_RGB32;

/* 測っている版。`root` はその版を作る DirectDraw の番号。 */
struct edition {
    const char *name;
    DWORD number;
    DWORD root;
};

static const struct edition EDITIONS[2] = {{"v2", 2, 3}, {"v3", 3, 1}};

/* 同じ名前と型の方法が、IDirect3DDevice2 と IDirect3DDevice3 で違う場所にある。IDirect3D2 と IDirect3D3 は CreateViewport まで同じ並びで、
 * ビューポートと材料は 2 の並びが 3 の頭と同じ。 */
#define DEVICE(method) (at->number == 2 ? ON(DEVICE2, device, method) : ON(DEVICE3, device, method))
#define ROOT(method) ((*(const DIRECT3D2VTBL *const *)root3d)->method)
#define VIEW(view, method) ON(VIEWPORT3, view, method)
#define MATERIAL(material, method) ON(MATERIAL3, material, method)

static const struct edition *at;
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

/* 版 `EDITIONS[version]` の入口と、`side` 四方の描画先の RGB Emulation の装置。 */
__attribute__((unused)) static void open_version(DWORD version, DWORD side) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 0, 0, 0, {PLAIN | SYSTEM | 0x2000, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    HRESULT hr;
    DWORD i;
    at = &EDITIONS[version];
    for (i = 0; i < 7; i++) {
        wanted.format[i] = SOFT_COLOR.format[i];
    }
    wanted.width = wanted.height = side;
    hr = ((CALL3)SLOT(dd[at->root], 0))(dd[at->root], &D3DS[version + 1].iid, &root3d);
    if (hr == 0) {
        hr = make(at->root, &wanted, &target);
    }
    if (hr == 0) {
        hr = version == 0 ? ROOT(create_device)(root3d, &SOFT_RGB, target, &device) : (*(const DIRECT3D3VTBL *const *)root3d)->create_device(root3d, &SOFT_RGB, target, &device, NULL);
    }
    if (hr != 0) {
        word("open", (DWORD)hr);
        ExitProcess(1);
    }
}

__attribute__((unused)) static void close_version(void) {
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
