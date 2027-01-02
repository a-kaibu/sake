/*
 * Direct3D 7 の描画の基礎 (D3D3): RGB Emulation の装置で BeginScene・EndScene・GetRenderTarget・
 * Clear を測る。Clear の色 (0xAARRGGBB) が 16 ビット (565) の描画先でどう丸まるか、矩形の切り抜き、
 * シーンの外での Clear、フラグや矩形の数の検査を書く。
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

/* IDirect3DDevice7 — GetRenderTarget (9)・Clear (10) までの位置だけ合わせる。 */
struct DEVV {
    UNKNOWN(DEV);
    void *get_caps;
    void *enum_texture_formats;
    HRESULT(WINAPI *begin_scene)(DEV *self);
    HRESULT(WINAPI *end_scene)(DEV *self);
    void *get_direct3d;
    HRESULT(WINAPI *set_render_target)(DEV *self, SURFACE *surface, DWORD flags);
    HRESULT(WINAPI *get_render_target)(DEV *self, SURFACE **surface);
    HRESULT(WINAPI *clear)(DEV *self, DWORD count, void *rects, DWORD flags, DWORD color, DWORD z, DWORD stencil);
};

struct DEV {
    DEVV *vtbl;
};

/* D3DRECT — 描画の矩形 (長方形を long 4 つで)。 */
typedef struct {
    LONG x1;
    LONG y1;
    LONG x2;
    LONG y2;
} D3DRECT;

#define D3DCLEAR_TARGET 0x1
#define D3DCLEAR_ZBUFFER 0x2
#define D3DCLEAR_STENCIL 0x4

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

/* 8x4 の 565 のオフスクリーン面 (3DDEVICE つき) を作る。 */
static SURFACE *render_target(DD *dd) {
    DDSURFACEDESC2 d;
    SURFACE *surface = NULL;
    zero_bytes(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.width = 8;
    d.height = 4;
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

/* 面を Lock して画素を 16 ビットずつ hex で書き、Unlock する。 */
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
    for (y = 0; y < 4; y++) {
        const BYTE *row = (const BYTE *)d.surface + (DWORD)y * (DWORD)d.pitch;
        put(tag);
        put(" row");
        put_hex((DWORD)y);
        put(" ");
        for (x = 0; x < 8; x++) {
            WORD px;
            px = (WORD)(row[x * 2] | ((DWORD)row[x * 2 + 1] << 8));
            put_hex(px);
            put(" ");
        }
        put("\r\n");
    }
    hr = surface->vtbl->unlock(surface, NULL);
    put(tag);
    put("-unlock=");
    put_hex((DWORD)hr);
    put("\r\n");
}

void entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    DEV *dev;
    HRESULT hr;
    D3DRECT all = {0, 0, 8, 4};
    D3DRECT part = {2, 1, 6, 3};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    m = LoadLibraryA("ddraw.dll");
    line("load", (DWORD)(size_t)m != 0);
    createex = (void *)GetProcAddress(m, "DirectDrawCreateEx");
    line("proc", (DWORD)(size_t)createex != 0);
    dd7 = NULL;
    hr = createex(NULL, (void **)&dd7, &IID_DD7, NULL);
    line("createex", (DWORD)hr);
    if (hr == 0) {
        line("coop", (DWORD)dd7->vtbl->set_cooperative_level(dd7, NULL, 8));
        d7 = NULL;
        hr = dd7->vtbl->query_interface(dd7, &IID_D3D7, (void **)&d7);
        line("qi", (DWORD)hr);
        rt = render_target(dd7);
        line("surface", (DWORD)(size_t)rt != 0);
        if (rt != NULL && hr == 0) {
            dev = NULL;
            hr = d7->vtbl->create_device(d7, &GUID_RGB, rt, &dev);
            line("dev", (DWORD)hr);
            if (hr == 0) {
                SURFACE *back = NULL;
                /* 描画先の問い合わせ: 同じ面か、参照は */
                hr = dev->vtbl->get_render_target(dev, &back);
                line("getrt", (DWORD)hr);
                line("getrt-same", (DWORD)(size_t)back == (DWORD)(size_t)rt);
                if (back != NULL) {
                    line("getrt-release", back->vtbl->release(back));
                }
                /* シーンの外での EndScene */
                hr = dev->vtbl->end_scene(dev);
                line("endscene-outside", (DWORD)hr);
                /* シーンの外で Clear — 色は 0xAARRGGBB */
                hr = dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0x00ff0000, 0, 0);
                line("clear-red", (DWORD)hr);
                dump(rt, "red");
                /* 色の丸め: 赤 1 は 5 ビットに丸めると 0 になるか */
                hr = dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0x00010000, 0, 0);
                line("clear-r1", (DWORD)hr);
                dump(rt, "r1");
                /* 赤の中間と緑・青の端 */
                hr = dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0x00080410, 0, 0);
                line("clear-mid", (DWORD)hr);
                dump(rt, "mid");
                /* 部分の矩形 */
                hr = dev->vtbl->clear(dev, 1, &part, D3DCLEAR_TARGET, 0x0000ff00, 0, 0);
                line("clear-part", (DWORD)hr);
                dump(rt, "part");
                /* 矩形の数 0 */
                hr = dev->vtbl->clear(dev, 0, NULL, D3DCLEAR_TARGET, 0x00ffffff, 0, 0);
                line("clear-zero", (DWORD)hr);
                dump(rt, "zero");
                /* フラグ 0 */
                hr = dev->vtbl->clear(dev, 1, &all, 0, 0x00ff0000, 0, 0);
                line("clear-noflags", (DWORD)hr);
                /* ZBUFFER (z の面は付けていない) */
                hr = dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0x000000ff, 0, 0);
                line("clear-z", (DWORD)hr);
                dump(rt, "zbuf");
                /* シーンの中では */
                hr = dev->vtbl->begin_scene(dev);
                line("beginscene", (DWORD)hr);
                hr = dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0x00ff00ff, 0, 0);
                line("clear-inscene", (DWORD)hr);
                dump(rt, "inscene");
                /* 二重の BeginScene */
                hr = dev->vtbl->begin_scene(dev);
                line("beginscene-twice", (DWORD)hr);
                hr = dev->vtbl->end_scene(dev);
                line("endscene", (DWORD)hr);
                /* 知らない桁を含む旗 */
                {
                    static const DWORD FLAGS[] = {4, 5, 6, 8, 9, 10, 0x10, 0x11, 0x101, 0x80000000u, 0x80000001u, 0x80000002u};
                    DWORD i;
                    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
                        line("clear-before", (DWORD)dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0x00102030, 0, 0));
                        line("flags", FLAGS[i]);
                        line("clear-odd", (DWORD)dev->vtbl->clear(dev, 1, &all, FLAGS[i], 0x00c08040, 0, 0));
                        dump(rt, "odd");
                    }
                }
                line("dev-release", dev->vtbl->release(dev));
            }
            rt->vtbl->release(rt);
        }
    }
    ExitProcess(42);
}
