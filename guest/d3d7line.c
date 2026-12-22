/*
 * Direct3D 7 のラインと三角形の追加の規則 (D3D3): RGB Emulation の装置で D3DPT_LINELIST・
 * D3DPT_LINESTRIP を描き、画素を読み戻して掃引の規則を測る。併せて三角形の端数の座標・
 * 共有辺の tie-break・カリングのレンダーステートを測る。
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

/* IDirect3DDevice7 — BeginScene (5)・EndScene (6)・Clear (10)・SetRenderState (20)・
 * DrawPrimitive (25) まで位置合わせ。 */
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
    void *pad0[9];
    HRESULT(WINAPI *set_render_state)(DEV *self, DWORD state, DWORD value);
    void *pad1[4];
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
#define D3DPT_LINELIST 2
#define D3DPT_LINESTRIP 3
#define D3DPT_TRIANGLELIST 4
#define D3DFVF_TLVERTEX 0x1c4

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

/* float のビットパターン */
#define F10 0x3f800000ul  /* 1.0 */
#define F125 0x3fa00000ul /* 1.25 */
#define F15 0x3fc00000ul  /* 1.5 */
#define F20 0x40000000ul  /* 2.0 */
#define F275 0x40300000ul /* 2.75 */
#define F30 0x40400000ul  /* 3.0 */
#define F35 0x40600000ul  /* 3.5 */
#define F40 0x40800000ul  /* 4.0 */
#define F60 0x40c00000ul  /* 6.0 */
#define F65 0x40d00000ul  /* 6.5 */
#define F675 0x40d80000ul /* 6.75 */
#define F70 0x40e00000ul  /* 7.0 */
#define F05 0x3f000000ul  /* 0.5 */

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

void entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    DEV *dev;
    HRESULT hr;
    TLV v[6];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    m = LoadLibraryA("ddraw.dll");
    createex = (void *)GetProcAddress(m, "DirectDrawCreateEx");
    dd7 = NULL;
    hr = createex(NULL, (void **)&dd7, &IID_DD7, NULL);
    if (hr != 0) ExitProcess(42);
    line("createex", (DWORD)hr);
    dd7->vtbl->set_cooperative_level(dd7, NULL, 8);
    d7 = NULL;
    hr = dd7->vtbl->query_interface(dd7, &IID_D3D7, (void **)&d7);
    rt = render_target(dd7);
    line("setup", (DWORD)hr);
    line("surface", (DWORD)(size_t)rt != 0);
    if (rt == NULL || hr != 0) ExitProcess(42);
    dev = NULL;
    hr = d7->vtbl->create_device(d7, &GUID_RGB, rt, &dev);
    line("dev", (DWORD)hr);
    if (hr != 0) ExitProcess(42);

    /* ライン: 水平の整数 (1,3)-(6,3) — 端の画素は入るか */
    v[0] = vert(F10, F30, 0x00ff0000);
    v[1] = vert(F60, F30, 0x00ff0000);
    draw_and_dump(dev, rt, "lh", v, 2, D3DPT_LINELIST);

    /* 逆向き (6,3)-(1,3) — 同じ画素か */
    v[0] = vert(F60, F30, 0x00ff0000);
    v[1] = vert(F10, F30, 0x00ff0000);
    draw_and_dump(dev, rt, "lhrev", v, 2, D3DPT_LINELIST);

    /* 垂直 (3,1)-(3,6) */
    v[0] = vert(F30, F10, 0x00ff0000);
    v[1] = vert(F30, F60, 0x00ff0000);
    draw_and_dump(dev, rt, "lv", v, 2, D3DPT_LINELIST);

    /* 45 度 (1,1)-(6,6) */
    v[0] = vert(F10, F10, 0x00ff0000);
    v[1] = vert(F60, F60, 0x00ff0000);
    draw_and_dump(dev, rt, "ldiag", v, 2, D3DPT_LINELIST);

    /* 浅い傾き (1,2)-(7,3) — dx 6 dy 1 */
    v[0] = vert(F10, F20, 0x00ff0000);
    v[1] = vert(F70, F30, 0x00ff0000);
    draw_and_dump(dev, rt, "lshallow", v, 2, D3DPT_LINELIST);

    /* 急な傾き (2,1)-(3,7) — dx 1 dy 6 */
    v[0] = vert(F20, F10, 0x00ff0000);
    v[1] = vert(F30, F70, 0x00ff0000);
    draw_and_dump(dev, rt, "lsteep", v, 2, D3DPT_LINELIST);

    /* 半画素 (1.5,3.5)-(6.5,3.5) */
    v[0] = vert(F15, F35, 0x00ff0000);
    v[1] = vert(F65, F35, 0x00ff0000);
    draw_and_dump(dev, rt, "lhalf", v, 2, D3DPT_LINELIST);

    /* 端数 (1.25,2.75)-(6.5,3.5) */
    v[0] = vert(F125, F275, 0x00ff0000);
    v[1] = vert(F65, F35, 0x00ff0000);
    draw_and_dump(dev, rt, "lfrac", v, 2, D3DPT_LINELIST);

    /* 縮んだ点 (4,4)-(4,4) */
    v[0] = vert(F40, F40, 0x00ff0000);
    v[1] = vert(F40, F40, 0x00ff0000);
    draw_and_dump(dev, rt, "lzero", v, 2, D3DPT_LINELIST);

    /* ストリップ (1,1)-(6,1)-(6,6) — 継ぎ目の画素 */
    v[0] = vert(F10, F10, 0x00ff0000);
    v[1] = vert(F60, F10, 0x00ff0000);
    v[2] = vert(F60, F60, 0x00ff0000);
    draw_and_dump(dev, rt, "lstrip", v, 3, D3DPT_LINESTRIP);

    /* 頂点の数 1 — 何も描かないはず */
    v[0] = vert(F10, F10, 0x00ff0000);
    draw_and_dump(dev, rt, "lone", v, 1, D3DPT_LINELIST);

    /* カリングのレンダーステート: 22 を 1 (D3DCULL_NONE) にすると時計回りも描くか。
     * 時計回り (1,1)-(1,7)-(7,1) の緑 */
    v[0] = vert(F10, F10, 0x0000ff00);
    v[1] = vert(F10, F70, 0x0000ff00);
    v[2] = vert(F70, F10, 0x0000ff00);
    line("cull-set1", (DWORD)dev->vtbl->set_render_state(dev, 22, 1));
    draw_and_dump(dev, rt, "tcullnone", v, 3, D3DPT_TRIANGLELIST);

    /* 22 を 2 (D3DCULL_CW) にすると反時計回りが消えるか。反時計回り (1,1)-(7,1)-(1,7) の赤 */
    v[0] = vert(F10, F10, 0x00ff0000);
    v[1] = vert(F70, F10, 0x00ff0000);
    v[2] = vert(F10, F70, 0x00ff0000);
    line("cull-set2", (DWORD)dev->vtbl->set_render_state(dev, 22, 2));
    draw_and_dump(dev, rt, "tcullcw", v, 3, D3DPT_TRIANGLELIST);

    line("dev-release", dev->vtbl->release(dev));
    ExitProcess(42);
    ExitProcess(42);
}
