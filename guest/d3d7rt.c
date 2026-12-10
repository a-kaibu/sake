/*
 * Direct3D 7 の描画先の差し替えと z バッファ (D3D2): GetCaps の内容、
 * SetRenderTarget の検査 (NULL・3DDEVICE の無い面・別の面)、z バッファを
 * くっつける CreateSurface+AddAttachedSurface と、z のある Clear を測る。
 *
 * 出力には実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

#define DDSCAPS_3DDEVICE 0x2000u
#define DDPF_ZBUFFER 0x400u
#define DDSCAPS_ZBUFFER 0x20000u
#define DDCAPS_ZBLT 0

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

struct DEVV {
    UNKNOWN(DEV);
    HRESULT(WINAPI *get_caps)(DEV *self, void *desc);
    void *enum_texture_formats;
    void *begin_scene;
    void *end_scene;
    void *get_direct3d;
    HRESULT(WINAPI *set_render_target)(DEV *self, SURFACE *surface, DWORD flags);
    HRESULT(WINAPI *get_render_target)(DEV *self, SURFACE **surface);
    HRESULT(WINAPI *clear)(DEV *self, DWORD count, void *rects, DWORD flags, DWORD color, DWORD z, DWORD stencil);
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

static void make_rt_desc(DDSURFACEDESC2 *d, int with3d) {
    zero_bytes(d, sizeof *d);
    d->size = sizeof *d;
    d->flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d->width = 8;
    d->height = 4;
    d->format.size = sizeof d->format;
    d->format.flags = DDPF_RGB;
    d->format.bit_count = 16;
    d->format.red_mask = 0xf800;
    d->format.green_mask = 0x7e0;
    d->format.blue_mask = 0x1f;
    d->caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY | (with3d ? DDSCAPS_3DDEVICE : 0);
}

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    SURFACE *rt2;
    SURFACE *plain;
    SURFACE *back;
    DEV *dev;
    DDSURFACEDESC2 desc;
    HRESULT hr;
    DWORD caps[64];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    m = LoadLibraryA("ddraw.dll");
    createex = (void *)GetProcAddress(m, "DirectDrawCreateEx");
    dd7 = NULL;
    hr = createex(NULL, (void **)&dd7, &IID_DD7, NULL);
    line("createex", (DWORD)hr);
    line("coop", (DWORD)dd7->vtbl->set_cooperative_level(dd7, NULL, 8));
    d7 = NULL;
    hr = dd7->vtbl->query_interface(dd7, &IID_D3D7, (void **)&d7);
    line("qi", (DWORD)hr);
    make_rt_desc(&desc, 1);
    rt = NULL;
    hr = dd7->vtbl->create_surface(dd7, &desc, &rt, NULL);
    line("surface", (DWORD)hr);
    {
        /* デバイスを作る前の z — 順序の依存を確かめる */
        DDSURFACEDESC2 zd;
        SURFACE *ze = NULL;
        zero_bytes(&zd, sizeof zd);
        zd.size = sizeof zd;
        zd.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
        zd.width = 8;
        zd.height = 4;
        zd.format.size = sizeof zd.format;
        zd.format.flags = DDPF_ZBUFFER;
        zd.format.bit_count = 16;
        zd.format.red_mask = 0xffff;
        zd.caps.caps = DDSCAPS_SYSTEMMEMORY | DDSCAPS_ZBUFFER;
        hr = dd7->vtbl->create_surface(dd7, &zd, &ze, NULL);
        line("z-early", (DWORD)hr);
        if (hr == 0) ze->vtbl->release(ze);
        /* 64x16 の大きさでも */
        zd.width = 64;
        zd.height = 16;
        ze = NULL;
        hr = dd7->vtbl->create_surface(dd7, &zd, &ze, NULL);
        line("z-big", (DWORD)hr);
        if (hr == 0) ze->vtbl->release(ze);
    }
    dev = NULL;
    hr = d7->vtbl->create_device(d7, &GUID_RGB, rt, &dev);
    line("dev-rgb", (DWORD)hr);
    /* GetCaps — 236 バイトを全部書く */
    zero_bytes(caps, sizeof caps);
    caps[0] = 236;
    hr = dev->vtbl->get_caps(dev, caps);
    line("getcaps", (DWORD)hr);
    for (i = 0; i < 59; i++) {
        put("caps");
        put_hex(i);
        put(" ");
        put_hex(caps[i]);
        put("\r\n");
    }
    /* SetRenderTarget の検査 */
    hr = dev->vtbl->set_render_target(dev, NULL, 0);
    line("setrt-null", (DWORD)hr);
    make_rt_desc(&desc, 0);
    plain = NULL;
    hr = dd7->vtbl->create_surface(dd7, &desc, &plain, NULL);
    line("surface-plain", (DWORD)hr);
    hr = dev->vtbl->set_render_target(dev, plain, 0);
    line("setrt-plain", (DWORD)hr);
    make_rt_desc(&desc, 1);
    rt2 = NULL;
    hr = dd7->vtbl->create_surface(dd7, &desc, &rt2, NULL);
    line("surface2", (DWORD)hr);
    hr = dev->vtbl->set_render_target(dev, rt2, 0);
    line("setrt-ok", (DWORD)hr);
    back = NULL;
    hr = dev->vtbl->get_render_target(dev, &back);
    line("getrt", (DWORD)hr);
    line("getrt-is-rt2", (DWORD)(size_t)back == (DWORD)(size_t)rt2);
    /* flags の違い */
    hr = dev->vtbl->set_render_target(dev, rt, 1);
    line("setrt-flags1", (DWORD)hr);
    hr = dev->vtbl->set_render_target(dev, rt, 99);
    line("setrt-flags99", (DWORD)hr);
    /* z バッファ — DDPF_ZBUFFER 形式の面を作ってアタッチ */
    zero_bytes(&desc, sizeof desc);
    desc.size = sizeof desc;
    desc.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    desc.width = 8;
    desc.height = 4;
    desc.format.size = sizeof desc.format;
    desc.format.flags = DDPF_ZBUFFER;
    desc.format.bit_count = 16;
    desc.format.red_mask = 0xffff;
    desc.caps.caps = DDSCAPS_SYSTEMMEMORY | DDSCAPS_ZBUFFER;
    {
        DWORD zbits;
        DWORD mems[3];
        mems[0] = DDSCAPS_SYSTEMMEMORY;
        mems[1] = 0;
        mems[2] = DDSCAPS_SYSTEMMEMORY | DDSCAPS_ZBUFFER;
        for (zbits = 16; zbits <= 32; zbits += 8) {
            DWORD mi;
            for (mi = 0; mi < 3; mi++) {
                SURFACE *zt = NULL;
                desc.format.bit_count = zbits;
                desc.format.red_mask = zbits == 32 ? 0xffffffffu : (1u << zbits) - 1u;
                desc.caps.caps = mems[mi] | DDSCAPS_ZBUFFER;
                if (mi == 1) desc.caps.caps = DDSCAPS_ZBUFFER;
                hr = dd7->vtbl->create_surface(dd7, &desc, &zt, NULL);
                put("zvar");
                put_hex(zbits);
                put("-");
                put_hex(mi);
                put("=0x");
                put_hex((DWORD)hr);
                put("\r\n");
                if (hr == 0) zt->vtbl->release(zt);
            }
        }
        desc.format.bit_count = 16;
        desc.format.red_mask = 0xffff;
        desc.caps.caps = DDSCAPS_SYSTEMMEMORY | DDSCAPS_ZBUFFER;
    }
    {
        SURFACE *zbuf = NULL;
        hr = dd7->vtbl->create_surface(dd7, &desc, &zbuf, NULL);
        line("zbuffer", (DWORD)hr);
        if (hr == 0) {
            hr = rt->vtbl->add_attached_surface(rt, zbuf);
            line("attach", (DWORD)hr);
            if (hr == 0) {
                hr = dev->vtbl->set_render_target(dev, rt, 0);
                line("setrt-z", (DWORD)hr);
                hr = dev->vtbl->clear(dev, 0, NULL, 3, 0, 0x8000, 0);
                line("clear-z", (DWORD)hr);
                hr = dev->vtbl->clear(dev, 0, NULL, 2, 0, 0x1234, 0);
                line("clear-zonly", (DWORD)hr);
            }
        }
    }
    ExitProcess(42);
    return 0;
}
