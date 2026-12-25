/* Direct2D の装置 (ID2D1Device) のゲストが使う、Direct3D 11 の装置の作り方と、装置に尋ねる値の書き方。 */
#ifndef SAKE_GUEST_D2DDEVICE_H
#define SAKE_GUEST_D2DDEVICE_H

#include "d2dtarget.h"

IMPORT DWORD WINAPI D3D11CreateDevice(void *adapter, DWORD type, HANDLE software, DWORD flags, const DWORD *levels, DWORD count, DWORD sdk, void **device, DWORD *level, void **context);
IMPORT DWORD WINAPI D2D1CreateDevice(void *dxgi, const DWORD *properties, void **device);

/* D3D_DRIVER_TYPE_WARP と D3D11_CREATE_DEVICE_BGRA_SUPPORT。 */
#define DRIVER_WARP 5u
#define BGRA_SUPPORT 0x20u
/* ID2D1Factory1::CreateDevice の番号。 */
#define FACTORY1_CREATE_DEVICE 17

static const DWORD iid_dxgi_device[4] = {0x54EC77FAu, 0x44E61377u, 0xFD88328Cu, 0x4CC8445Fu};

static void *d3d, *immediate, *dxgi;

/* 旗 `flags` の描画器の装置と、その IDXGIDevice。 */
static inline void device_start(DWORD flags) {
    DWORD level = 0;
    line("d3d11", D3D11CreateDevice(NULL, DRIVER_WARP, NULL, flags, NULL, 0, 7, &d3d, &level, &immediate));
    line("dxgi", SLOT(CALL2, d3d, D3D9_QUERY_INTERFACE)(d3d, (DWORD)iid_dxgi_device, (DWORD)&dxgi));
}

static inline void device_end(void) {
    SLOT(CALL0, dxgi, D3D9_RELEASE)(dxgi);
    SLOT(CALL0, immediate, D3D9_RELEASE)(immediate);
    SLOT(CALL0, d3d, D3D9_RELEASE)(d3d);
}

static const struct {
    const char *name;
    DWORD iid[4];
} device_faces[] = {
    {"device", {0x47DD575Du, 0x4CDDAC05u, 0x029B4980u, 0x4CF416CDu}},
    {"device1", {0xD21768E1u, 0x482323A4u, 0x3E7C4BA1u, 0x58D685BAu}},
    {"context1", {0xD37F57E4u, 0x459F6908u, 0x2FE799A1u, 0x8799F724u}},
    {"dxgidevice", {0x54EC77FAu, 0x44E61377u, 0xFD88328Cu, 0x4CC8445Fu}},
    {"dxgisurface", {0xCAFCB56Cu, 0x48896AC3u, 0x239E47BFu, 0xEC60D2BBu}},
};

static inline void all_faces(const char *name, void *object) {
    DWORD i;
    faces(name, object);
    for (i = 0; i < sizeof device_faces / sizeof device_faces[0]; i++) {
        face(name, object, device_faces[i].name, device_faces[i].iid);
    }
}

/* 方法 `slot` が出力先へ書くポインタの種類と、放した後の参照の数。 */
static inline void part(const char *name, void *object, DWORD slot, const void *wanted) {
    void *got = UNTOUCHED;
    SLOT(CALL1, object, slot)(object, (DWORD)&got);
    put(name);
    put(" out=");
    put_hex(kind_of(got));
    put(" same=");
    put_hex((DWORD)(got == wanted));
    if (kind_of(got) == 1) {
        put(" refs=");
        put_hex(SLOT(CALL0, got, D3D9_RELEASE)(got));
    }
    put("\r\n");
}

#endif
