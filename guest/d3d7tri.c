/*
 * Direct3D 7 の三角形のラスタライズ (D3D3): RGB Emulation の装置で D3DPT_TRIANGLELIST の
 * D3DFVF_TLVERTEX を描き、画素を読み戻して掃引の規則 (どの画素が灯るか・色の内挿) を測る。
 *
 * float は __fltused を避けるため dword のビットパターンで書く (x86 stdcall では同じ並び)。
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
    void *rest[3];
};

struct D7 {
    D7V *vtbl;
};

/* IDirect3DDevice7 — BeginScene (5)・EndScene (6)・Clear (10)・DrawPrimitive (25) まで位置合わせ。 */
struct DEVV {
    UNKNOWN(DEV);
    void *get_caps;
    void *enum_texture_formats;
    HRESULT(WINAPI *begin_scene)(DEV *self);
    HRESULT(WINAPI *end_scene)(DEV *self);
    void *get_direct3d;
    void *set_render_target;
    HRESULT(WINAPI *get_render_target)(DEV *self, SURFACE **surface);
    HRESULT(WINAPI *clear)(DEV *self, DWORD count, void *rects, DWORD flags, DWORD color, DWORD z, DWORD stencil);
    void *pad[14];
    HRESULT(WINAPI *draw_primitive)(DEV *self, DWORD primtype, DWORD fvf, void *vertices, DWORD count, DWORD flags);
};

struct DEV {
    DEVV *vtbl;
};

typedef struct {
    LONG x1;
    LONG y1;
    LONG x2;
    LONG y2;
} D3DRECT;

#define D3DCLEAR_TARGET 0x1
#define D3DPT_TRIANGLELIST 4
#define D3DPT_TRIANGLESTRIP 5
#define D3DFVF_TLVERTEX 0x1c4

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

/* float のビットパターン: 0.0=0 0.5=0x3f000000 1.0=0x3f800000 1.5=0x3fc00000 7.0=0x40e00000 7.5=0x40f00000 */
#define F05 0x3f000000ul
#define F10 0x3f800000ul
#define F15 0x3fc00000ul
#define F70 0x40e00000ul
#define F75 0x40f00000ul
#define F25 0x40200000ul
#define F45 0x40900000ul

/* TLVERTEX は 32 バイト: sx sy sz rhw color specular tu tv。 */
typedef struct {
    DWORD sx;
    DWORD sy;
    DWORD sz;
    DWORD rhw;
    DWORD color;
    DWORD specular;
    DWORD tu;
    DWORD tv;
} TLV;

static TLV vert(DWORD x, DWORD y, DWORD color) {
    TLV v;
    v.sx = x;
    v.sy = y;
    v.sz = F05;
    v.rhw = F10;
    v.color = color;
    v.specular = 0;
    v.tu = 0;
    v.tv = 0;
    return v;
}

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

static SURFACE *render_target(DD *dd) {
    DDSURFACEDESC2 d;
    SURFACE *surface = NULL;
    zero_bytes(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.width = 8;
    d.height = 8;
    d.format.size = sizeof d.format;
    d.format.flags = DDPF_RGB;
    d.format.bit_count = 16;
    d.format.red_mask = 0xf800;
    d.format.green_mask = 0x7e0;
    d.format.blue_mask = 0x1f;
    d.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY | DDSCAPS_3DDEVICE;
    if (dd->vtbl->create_surface(dd, &d, &surface, NULL) != 0) return NULL;
    return surface;
}

static void dump(SURFACE *surface, const char *tag) {
    DDSURFACEDESC2 d;
    HRESULT hr;
    int x, y;
    zero_bytes(&d, sizeof d);
    d.size = sizeof d;
    hr = surface->vtbl->lock(surface, NULL, &d, 0, NULL);
    put(tag);
    put("-lock=");
    put_hex((DWORD)hr);
    put("\r\n");
    if (hr != 0) return;
    for (y = 0; y < 8; y++) {
        const BYTE *row = (const BYTE *)d.surface + (DWORD)y * (DWORD)d.pitch;
        put(tag);
        put(" ");
        for (x = 0; x < 8; x++) {
            WORD px;
            px = (WORD)(row[x * 2] | ((DWORD)row[x * 2 + 1] << 8));
            if (px != 0) {
                put_hex((DWORD)x);
                put(":");
                put_hex(px);
                put(" ");
            }
        }
        put("\r\n");
    }
    surface->vtbl->unlock(surface, NULL);
}

static void draw_and_dump(DEV *dev, SURFACE *rt, const char *tag, TLV *verts, DWORD count, DWORD primtype) {
    HRESULT hr;
    D3DRECT all = {0, 0, 8, 8};
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    dev->vtbl->begin_scene(dev);
    hr = dev->vtbl->draw_primitive(dev, primtype, D3DFVF_TLVERTEX, verts, count, 0);
    dev->vtbl->end_scene(dev);
    put(tag);
    put("=");
    put_hex((DWORD)hr);
    put("\r\n");
    dump(rt, tag);
}

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    DEV *dev;
    HRESULT hr;
    TLV tri[6];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    m = LoadLibraryA("ddraw.dll");
    createex = (void *)GetProcAddress(m, "DirectDrawCreateEx");
    dd7 = NULL;
    hr = createex(NULL, (void **)&dd7, &IID_DD7, NULL);
    if (hr != 0) return 42;
    line("createex", (DWORD)hr);
    dd7->vtbl->set_cooperative_level(dd7, NULL, 8);
    d7 = NULL;
    hr = dd7->vtbl->query_interface(dd7, &IID_D3D7, (void **)&d7);
    rt = render_target(dd7);
    line("setup", (DWORD)hr);
    line("surface", (DWORD)(size_t)rt != 0);
    if (rt == NULL || hr != 0) return 42;
    dev = NULL;
    hr = d7->vtbl->create_device(d7, &GUID_RGB, rt, &dev);
    line("dev", (DWORD)hr);
    if (hr != 0) return 42;

    /* A: 整数の直角三角形 (1,1)-(7,1)-(1,7) 反時計回り、一色の赤 */
    tri[0] = vert(F10, F10, 0x00ff0000);
    tri[1] = vert(F70, F10, 0x00ff0000);
    tri[2] = vert(F10, F70, 0x00ff0000);
    draw_and_dump(dev, rt, "intccw", tri, 3, D3DPT_TRIANGLELIST);

    /* B: 同じ頂点を時計回りに — カリングの既定が見える */
    tri[0] = vert(F10, F10, 0x0000ff00);
    tri[1] = vert(F10, F70, 0x0000ff00);
    tri[2] = vert(F70, F10, 0x0000ff00);
    draw_and_dump(dev, rt, "intcw", tri, 3, D3DPT_TRIANGLELIST);

    /* C: 半画素ずらし (1.5,1.5)-(7.5,1.5)-(1.5,7.5) — 中心の標本化が見える */
    tri[0] = vert(F15, F15, 0x000000ff);
    tri[1] = vert(F75, F15, 0x000000ff);
    tri[2] = vert(F15, F75, 0x000000ff);
    draw_and_dump(dev, rt, "half", tri, 3, D3DPT_TRIANGLELIST);

    /* D: 頂点ごとに違う色 (赤・緑・青) — 内挿が見える */
    tri[0] = vert(F10, F10, 0x00ff0000);
    tri[1] = vert(F70, F10, 0x0000ff00);
    tri[2] = vert(F10, F70, 0x000000ff);
    draw_and_dump(dev, rt, "gouraud", tri, 3, D3DPT_TRIANGLELIST);

    /* E: 頂点の数 0、3 でない数、悪い種類 */
    {
        HRESULT hr2;
        dev->vtbl->begin_scene(dev);
        hr2 = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, tri, 0, 0);
        line("draw-zero", (DWORD)hr2);
        hr2 = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, tri, 4, 0);
        line("draw-four", (DWORD)hr2);
        hr2 = dev->vtbl->draw_primitive(dev, 99, D3DFVF_TLVERTEX, tri, 3, 0);
        line("draw-badtype", (DWORD)hr2);
        hr2 = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, 0, tri, 3, 0);
        line("draw-badfvf", (DWORD)hr2);
        dev->vtbl->end_scene(dev);
    }

    /* F2: 旗つきの DrawPrimitive — シーンの中で */
    dev->vtbl->begin_scene(dev);
    hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, tri, 3, 1);
    line("draw-fwait", (DWORD)hr);
    hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, tri, 3, 2);
    line("draw-foutoforder", (DWORD)hr);
    hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, tri, 3, 4);
    line("draw-fdonotclip", (DWORD)hr);
    hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, tri, 3, 8);
    line("draw-fdonotupdate", (DWORD)hr);
    hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, tri, 3, 16);
    line("draw-fdonotlight", (DWORD)hr);
    hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, tri, 3, 32);
    line("draw-f32", (DWORD)hr);
    dev->vtbl->end_scene(dev);

    /* F: シーンの外での DrawPrimitive */
    hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, tri, 3, 0);
    line("draw-outside", (DWORD)hr);

    /* G: ストリップ — 4 頂点で三角形 2 枚 */
    tri[0] = vert(F10, F10, 0x00ff00ff);
    tri[1] = vert(F10, F45, 0x00ff00ff);
    tri[2] = vert(F45, F10, 0x00ff00ff);
    tri[3] = vert(F45, F45, 0x00ff00ff);
    draw_and_dump(dev, rt, "strip", tri, 4, D3DPT_TRIANGLESTRIP);

    line("dev-release", dev->vtbl->release(dev));
    ExitProcess(42);
    return 42;
}
