/*
 * Direct3D 7 の装置ごとの深度の形式とテクスチャの形式、深度の形式ごとの装置の作成と、ステンシルを含む Clear。
 *
 * 協調レベルは DDSCL_NORMAL で、画面には出さない。面は深度と描画先だけで、面の間の転送はしない。
 */
#include "out.h"
#include "ddraw.h"

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *driver, void **dd, const GUID *iid, void *outer);

static const GUID IID_DD7 = {0x15e65ec0u, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77u, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60u, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID GUID_HAL = {0x84e63de0u, 0x46aa, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}};
static const GUID GUID_TNL = {0xf5049e78u, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};

typedef HRESULT(WINAPI *CALL1)(void *self);
typedef HRESULT(WINAPI *ENUM)(void *self, const GUID *guid, void *callback, void *context);
typedef HRESULT(WINAPI *TEXTURES)(void *self, void *callback, void *context);
typedef HRESULT(WINAPI *CREATE_DEVICE)(void *self, const GUID *guid, SURFACE *target, void **device);
typedef HRESULT(WINAPI *CLEAR)(void *self, DWORD count, void *rects, DWORD flags, DWORD color, DWORD z, DWORD stencil);
#define SLOT(object, at) ((*(void ***)(object))[at])

#define D3DCLEAR_ZBUFFER 2u
#define D3DCLEAR_STENCIL 4u
#define D3DENUMRET_OK 1

static DDSURFACEDESC2 desc;
static DDPIXELFORMAT depths[32];
static DWORD depth_count;

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

static void word(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void format_row(const char *name, const DDPIXELFORMAT *format) {
    put(name);
    word("size", format->size);
    word("flags", format->flags);
    word("fourcc", format->four_cc);
    word("bits", format->bit_count);
    word("r", format->red_mask);
    word("g", format->green_mask);
    word("b", format->blue_mask);
    word("a", format->alpha_mask);
    put("\r\n");
}

static HRESULT WINAPI each_depth(DDPIXELFORMAT *format, void *context) {
    (void)context;
    format_row("  zformat", format);
    if (depth_count < 32) {
        depths[depth_count++] = *format;
    }
    return D3DENUMRET_OK;
}

static HRESULT WINAPI each_texture(DDPIXELFORMAT *format, void *context) {
    (void)context;
    format_row("  texture", format);
    return D3DENUMRET_OK;
}

static SURFACE *make(DD *dd, DWORD caps, const DDPIXELFORMAT *format, HRESULT *hr) {
    SURFACE *made = NULL;
    zero(&desc, sizeof desc);
    desc.size = sizeof desc;
    desc.flags = format != NULL ? 0x1007 : 7;
    desc.width = 64;
    desc.height = 48;
    desc.caps.caps = caps;
    if (format != NULL) {
        desc.format = *format;
    }
    *hr = dd->vtbl->create_surface(dd, &desc, &made, NULL);
    return made;
}

static void clears(void *device) {
    CLEAR clear = (CLEAR)SLOT(device, 10);
    word("stencil", (DWORD)clear(device, 0, NULL, D3DCLEAR_STENCIL, 0, 0x3f800000u, 0x55));
    word("both", (DWORD)clear(device, 0, NULL, D3DCLEAR_STENCIL | D3DCLEAR_ZBUFFER, 0, 0x3f800000u, 0x55));
    word("depth", (DWORD)clear(device, 0, NULL, D3DCLEAR_ZBUFFER, 0, 0x3f800000u, 0));
}

/* 装置 `guid` の描画先 `target` に、深度の面 `format` (NULL なら付けない) を付けて装置を作り、Clear する。 */
static void with_depth(DD *dd, void *d3d, const GUID *guid, DWORD memory, const DDPIXELFORMAT *format) {
    SURFACE *target;
    SURFACE *depth = NULL;
    void *device = NULL;
    HRESULT hr;
    target = make(dd, 0x2040u | memory, NULL, &hr);
    if (target == NULL) {
        line("  target", (DWORD)hr);
        return;
    }
    if (format != NULL) {
        depth = make(dd, 0x20000u | memory, format, &hr);
        put("  with");
        word("flags", format->flags);
        word("bits", format->bit_count);
        word("zmask", format->green_mask);
        word("smask", format->blue_mask);
        word("create", (DWORD)hr);
        if (depth == NULL) {
            put("\r\n");
            target->vtbl->release(target);
            return;
        }
        word("attach", (DWORD)target->vtbl->add_attached_surface(target, depth));
    } else {
        put("  without");
    }
    hr = ((CREATE_DEVICE)SLOT(d3d, 4))(d3d, guid, target, &device);
    word("device", (DWORD)hr);
    if (hr == 0) {
        clears(device);
        word("release", (DWORD)((CALL1)SLOT(device, 2))(device));
    }
    put("\r\n");
    if (depth != NULL) {
        target->vtbl->delete_attached_surface(target, 0, depth);
        depth->vtbl->release(depth);
    }
    target->vtbl->release(target);
}

static void kind(const char *name, DD *dd, void *d3d, const GUID *guid, DWORD memory) {
    SURFACE *target;
    void *device = NULL;
    HRESULT hr;
    DWORD i;
    put(name);
    put("\r\n");
    depth_count = 0;
    line("  enum.depth", (DWORD)((ENUM)SLOT(d3d, 6))(d3d, guid, (void *)each_depth, NULL));
    target = make(dd, 0x2040u | memory, NULL, &hr);
    if (target != NULL) {
        hr = ((CREATE_DEVICE)SLOT(d3d, 4))(d3d, guid, target, &device);
        line("  device", (DWORD)hr);
        if (hr == 0) {
            line("  enum.texture", (DWORD)((TEXTURES)SLOT(device, 4))(device, (void *)each_texture, NULL));
            ((CALL1)SLOT(device, 2))(device);
        }
        target->vtbl->release(target);
    }
    with_depth(dd, d3d, guid, memory, NULL);
    for (i = 0; i < depth_count; i++) {
        with_depth(dd, d3d, guid, memory, &depths[i]);
    }
}

void entry(void) {
    DD *dd = NULL;
    void *d3d = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddzfmt: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_DD7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    line("query", (DWORD)dd->vtbl->query_interface(dd, &IID_D3D7, &d3d));
    kind("rgb", dd, d3d, &GUID_RGB, 0x800u);
    kind("hal", dd, d3d, &GUID_HAL, 0x4000u);
    kind("tnl", dd, d3d, &GUID_TNL, 0x4000u);
    put("ddzfmt: exit\r\n");
    ExitProcess(42);
}
