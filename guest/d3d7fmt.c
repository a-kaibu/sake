/*
 * Direct3D 7 のテクスチャの形式の列挙 (D3D2): RGB Emulation の装置で
 * EnumTextureFormats を呼び、返ってくる形式の flags・fourcc・bit count・
 * マスクを並べる。途中で止める戻り値の検証と、NULL のコールバックの結果も書く。
 *
 * 出力には実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

#define DDSCAPS_3DDEVICE 0x2000u

typedef void *HMODULE;
IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE mod, const char *name);

typedef struct D7V D7V;
typedef struct D7 D7;
typedef struct DEVV DEVV;
typedef struct DEV DEV;

struct D7V {
    UNKNOWN(D7);
    METHOD(enum_devices, D7 *self, void *cb, void *ctx);
    METHOD(create_device, D7 *self, const GUID *guid, SURFACE *surface, DEV **device);
    METHOD(create_vertex_buffer, D7 *self, void *desc, void **vb, DWORD flags);
    METHOD(enum_zbuffer_formats, D7 *self, const GUID *guid, void *cb, void *ctx);
    METHOD(evict_managed_textures, D7 *self);
};

struct D7 {
    D7V *vtbl;
};

/* IDirect3DDevice7 — EnumTextureFormats (4) までの位置だけ合わせる。 */
struct DEVV {
    UNKNOWN(DEV);
    void *get_caps;
    HRESULT(WINAPI *enum_texture_formats)(DEV *self, void *cb, void *ctx);
    void *begin_scene;
    void *end_scene;
};

struct DEV {
    DEVV *vtbl;
};

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

typedef struct FMT {
    DWORD size;
    DWORD flags;
    DWORD fourcc;
    DWORD bit_count;
    DWORD red_mask;
    DWORD green_mask;
    DWORD blue_mask;
    DWORD alpha_mask;
} FMT;

static DWORD seen;

static HRESULT WINAPI formats_cb(FMT *fmt, void *ctx) {
    (void)ctx;
    put("fmt");
    put_hex(seen);
    put(" fl ");
    put_hex(fmt->flags);
    put(" cc ");
    put_hex(fmt->fourcc);
    put(" bc ");
    put_hex(fmt->bit_count);
    put(" r ");
    put_hex(fmt->red_mask);
    put(" g ");
    put_hex(fmt->green_mask);
    put(" b ");
    put_hex(fmt->blue_mask);
    put(" a ");
    put_hex(fmt->alpha_mask);
    put("\r\n");
    seen++;
    return 1; /* 続ける */
}

static HRESULT WINAPI cancel_cb(FMT *fmt, void *ctx) {
    (void)fmt;
    (void)ctx;
    seen++;
    return 0; /* 止める */
}

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    DEV *dev;
    DDSURFACEDESC2 desc;
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    m = LoadLibraryA("ddraw.dll");
    line("load", (DWORD)(size_t)m != 0);
    createex = (void *)GetProcAddress(m, "DirectDrawCreateEx");
    dd7 = NULL;
    hr = createex(NULL, (void **)&dd7, &IID_DD7, NULL);
    line("createex", (DWORD)hr);
    line("coop", (DWORD)dd7->vtbl->set_cooperative_level(dd7, NULL, 8));
    d7 = NULL;
    hr = dd7->vtbl->query_interface(dd7, &IID_D3D7, (void **)&d7);
    line("qi", (DWORD)hr);
    zero_bytes(&desc, sizeof desc);
    desc.size = sizeof desc;
    desc.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    desc.width = 8;
    desc.height = 4;
    desc.format.size = sizeof desc.format;
    desc.format.flags = DDPF_RGB;
    desc.format.bit_count = 16;
    desc.format.red_mask = 0xf800;
    desc.format.green_mask = 0x7e0;
    desc.format.blue_mask = 0x1f;
    desc.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY | DDSCAPS_3DDEVICE;
    rt = NULL;
    hr = dd7->vtbl->create_surface(dd7, &desc, &rt, NULL);
    line("surface", (DWORD)hr);
    dev = NULL;
    hr = d7->vtbl->create_device(d7, &GUID_RGB, rt, &dev);
    line("dev-rgb", (DWORD)hr);
    seen = 0;
    hr = dev->vtbl->enum_texture_formats(dev, formats_cb, NULL);
    line("enum", (DWORD)hr);
    line("count", seen);
    /* 途中で止める */
    seen = 0;
    hr = dev->vtbl->enum_texture_formats(dev, cancel_cb, NULL);
    line("enum-cancel", (DWORD)hr);
    line("cancel-count", seen);
    /* NULL のコールバック */
    hr = dev->vtbl->enum_texture_formats(dev, NULL, NULL);
    line("enum-null", (DWORD)hr);
    ExitProcess(42);
    return 0;
}
