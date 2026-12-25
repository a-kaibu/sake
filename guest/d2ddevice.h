/* Direct2D の装置と文脈 (ID2D1Device・ID2D1DeviceContext) のゲストが使う、Direct3D 11 の装置の作り方と、装置と文脈に尋ねる値の書き方。 */
#ifndef SAKE_GUEST_D2DDEVICE_H
#define SAKE_GUEST_D2DDEVICE_H

#include "d2dtarget.h"

IMPORT DWORD WINAPI D3D11CreateDevice(void *adapter, DWORD type, HANDLE software, DWORD flags, const DWORD *levels, DWORD count, DWORD sdk, void **device, DWORD *level, void **context);
IMPORT DWORD WINAPI D2D1CreateDevice(void *dxgi, const DWORD *properties, void **device);
IMPORT DWORD WINAPI D2D1CreateDeviceContext(void *surface, const DWORD *properties, void **context);

/* D3D_DRIVER_TYPE_WARP と D3D11_CREATE_DEVICE_BGRA_SUPPORT。 */
#define DRIVER_WARP 5u
#define BGRA_SUPPORT 0x20u
/* ID2D1Factory1::CreateDevice の番号。 */
#define FACTORY1_CREATE_DEVICE 17

/* ID3D11Device::CreateTexture2D と、ID2D1Bitmap1::GetOptions・GetSurface の番号。 */
#define D3D_CREATE_TEXTURE_2D 5
#define BITMAP1_GET_OPTIONS 12
#define BITMAP1_GET_SURFACE 13
/* ID3D11DeviceContext の Map・Unmap・CopyResource の番号。 */
#define D3D_MAP 14
#define D3D_UNMAP 15
#define D3D_COPY_RESOURCE 47

static const DWORD iid_dxgi_surface[4] = {0xCAFCB56Cu, 0x48896AC3u, 0x239E47BFu, 0xEC60D2BBu};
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

static inline void context_state(const char *name, void *context) {
    DWORD got[8];
    put(name);
    put("\r\n");
    structure("  format", context, TARGET_GET_PIXEL_FORMAT, 2);
    structure("  size", context, TARGET_GET_SIZE, 2);
    structure("  pixels", context, TARGET_GET_PIXEL_SIZE, 2);
    fill(got, 8);
    SLOT(CALL2, context, TARGET_GET_DPI)(context, (DWORD)&got[0], (DWORD)&got[1]);
    words("  dpi", got, 3);
    line("  largest", SLOT(CALL0, context, TARGET_GET_MAXIMUM_BITMAP_SIZE)(context));
    line("  antialias", SLOT(CALL0, context, TARGET_GET_ANTIALIAS_MODE)(context));
    line("  text antialias", SLOT(CALL0, context, TARGET_GET_TEXT_ANTIALIAS_MODE)(context));
    line("  blend", SLOT(CALL0, context, CONTEXT_GET_PRIMITIVE_BLEND)(context));
    line("  unit", SLOT(CALL0, context, CONTEXT_GET_UNIT_MODE)(context));
    fill(got, 8);
    SLOT(CALL1, context, CONTEXT_GET_RENDERING_CONTROLS)(context, (DWORD)got);
    words("  controls", got, 4);
    part("  target", context, CONTEXT_GET_TARGET, NULL);
}

/* 装置の文脈を、選択肢 `options` で作る。 */
static inline void *context_new(void *device, DWORD options) {
    void *made = UNTOUCHED;
    DWORD hr = SLOT(CALL2, device, D2D_DEVICE_CREATE_DEVICE_CONTEXT)(device, options, (DWORD)&made);
    put_hex(options);
    made_line(" context", hr, &made);
    return hr == 0 ? made : NULL;
}

/* 工場と、面を作れる Direct3D 11 の装置を用意する。 */
static inline void measure_start(const char *name) {
    put(name);
    put(": start\r\n");
    line("factory", D2D1CreateFactory(0, d2d_faces[2].iid, NULL, &factory));
    device_start(BGRA_SUPPORT);
}

static inline void measure_end(const char *name) {
    device_end();
    target_end(name);
}

/* 工場の CreateDevice の装置。 */
static inline void *device_new(void) {
    void *made = NULL;
    SLOT(CALL2, factory, FACTORY1_CREATE_DEVICE)(factory, (DWORD)dxgi, (DWORD)&made);
    return made;
}

/* 形式 `format`、使い方 `usage`、結び付け `bind`、CPU の読み書き `cpu` のテクスチャ。 */
static inline void *texture_new(DWORD width, DWORD height, DWORD format, DWORD usage, DWORD bind, DWORD cpu) {
    DWORD desc[11];
    void *made = NULL;
    desc[0] = width;
    desc[1] = height;
    desc[2] = 1;
    desc[3] = 1;
    desc[4] = format;
    desc[5] = 1;
    desc[6] = 0;
    desc[7] = usage;
    desc[8] = bind;
    desc[9] = cpu;
    desc[10] = 0;
    if (SLOT(CALL3, d3d, D3D_CREATE_TEXTURE_2D)(d3d, (DWORD)desc, 0, (DWORD)&made) != 0) {
        put("texture: failed\r\n");
    }
    return made;
}

static inline void *surface_of(void *texture) {
    void *made = NULL;
    SLOT(CALL2, texture, D3D9_QUERY_INTERFACE)(texture, (DWORD)iid_dxgi_surface, (DWORD)&made);
    return made;
}

static inline void bitmap_state(const char *name, void *bitmap) {
    DWORD got[4];
    put(name);
    put("\r\n");
    structure("  size", bitmap, BITMAP_GET_SIZE, 2);
    structure("  pixels", bitmap, BITMAP_GET_PIXEL_SIZE, 2);
    structure("  format", bitmap, BITMAP_GET_PIXEL_FORMAT, 2);
    fill(got, 4);
    SLOT(CALL2, bitmap, BITMAP_GET_DPI)(bitmap, (DWORD)&got[0], (DWORD)&got[1]);
    words("  dpi", got, 3);
    line("  options", SLOT(CALL0, bitmap, BITMAP1_GET_OPTIONS)(bitmap));
}

/* 面から作るビットマップの答え。properties は D2D1_BITMAP_PROPERTIES1。 */
static inline void *shared(const char *name, void *context, void *surface, const DWORD *properties) {
    void *made = UNTOUCHED;
    DWORD hr = SLOT(CALL3, context, CONTEXT_CREATE_BITMAP_FROM_DXGI_SURFACE)(context, (DWORD)surface, (DWORD)properties, (DWORD)&made);
    made_line(name, hr, &made);
    return hr == 0 ? made : NULL;
}

/* テクスチャの画素を、同じ値の行を畳んで書く。 */
static inline void texture_rows(const char *name, void *texture, DWORD width, DWORD height, DWORD format) {
    void *read = texture_new(width, height, format, 3, 0, 0x20000);
    DWORD mapped[3], x, y;
    const DWORD *above = NULL;
    SLOT(CALL2, immediate, D3D_COPY_RESOURCE)(immediate, (DWORD)read, (DWORD)texture);
    put(name);
    line(" map", SLOT(CALL5, immediate, D3D_MAP)(immediate, (DWORD)read, 0, 1, 0, (DWORD)mapped));
    for (y = 0; y < height; y++) {
        const DWORD *row = (const DWORD *)(mapped[0] + y * mapped[1]);
        DWORD same = above != NULL;
        for (x = 0; same && x < width; x++) {
            same = row[x] == above[x];
        }
        if (same) {
            put(" =\r\n");
        } else {
            words("", row, width);
        }
        above = row;
    }
    SLOT(CALL2, immediate, D3D_UNMAP)(immediate, (DWORD)read, 0);
    SLOT(CALL0, read, D3D9_RELEASE)(read);
}

#endif
