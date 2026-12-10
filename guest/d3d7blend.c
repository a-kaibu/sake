/*
 * Direct3D 7 のアルファブレンド (D3D2): ALPHABLENDENABLE・SRCBLEND・DESTBLEND の
 * 算術を測る。一色の三角形を決めた色の上に描き、画素を読み戻して混ぜ方を確かめる。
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
    void *create_vertex_buffer;
    void *enum_zbuffer_formats;
    void *evict_managed_textures;
};

struct D7 {
    D7V *vtbl;
};

/* DrawPrimitive (25) まで位置合わせ。 */
struct DEVV {
    UNKNOWN(DEV);
    void *get_caps;
    void *enum_texture_formats;
    HRESULT(WINAPI *begin_scene)(DEV *self);
    HRESULT(WINAPI *end_scene)(DEV *self);
    void *get_direct3d;
    void *set_render_target;
    void *get_render_target;
    HRESULT(WINAPI *clear)(DEV *self, DWORD count, void *rects, DWORD flags, DWORD color, DWORD z, DWORD stencil);
    void *set_transform;
    void *get_transform;
    void *set_viewport;
    void *multiply_transform;
    void *get_viewport;
    void *set_material;
    void *get_material;
    void *set_light;
    void *get_light;
    HRESULT(WINAPI *set_render_state)(DEV *self, DWORD state, DWORD value);
    HRESULT(WINAPI *get_render_state)(DEV *self, DWORD state, DWORD *value);
    void *begin_state_block;
    void *end_state_block;
    void *pre_load;
    HRESULT(WINAPI *draw_primitive)(DEV *self, DWORD primtype, DWORD fvf, void *vertices, DWORD count, DWORD flags);
};

struct DEV {
    DEVV *vtbl;
};

typedef struct {
    long x1;
    long y1;
    long x2;
    long y2;
} D3DRECT;

#define D3DCLEAR_TARGET 0x1
#define D3DPT_TRIANGLELIST 4
#define D3DFVF_TLVERTEX 0x1c4

#define D3DRS_ALPHABLENDENABLE 27
#define D3DRS_SRCBLEND 19
#define D3DRS_DESTBLEND 20
#define D3DBLEND_ZERO 1
#define D3DBLEND_ONE 2
#define D3DBLEND_SRCCOLOR 3
#define D3DBLEND_INVSRCCOLOR 4
#define D3DBLEND_SRCALPHA 5
#define D3DBLEND_INVSRCALPHA 6
#define D3DBLEND_DESTALPHA 7
#define D3DBLEND_INVDESTALPHA 8
#define D3DBLEND_DESTCOLOR 9
#define D3DBLEND_INVDESTCOLOR 10

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

#define F10 0x3f800000ul  /* 1.0 */
#define F05 0x3f000000ul  /* 0.5 */
#define F70 0x40e00000ul  /* 7.0 */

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

/* 面の中央の画素を一つ読む */
static DWORD peek(SURFACE *surface) {
    DDSURFACEDESC2 d;
    HRESULT hr;
    DWORD px = 0xdead;
    zero_bytes(&d, sizeof d);
    d.size = sizeof d;
    hr = surface->vtbl->lock(surface, NULL, &d, 0, NULL);
    if (hr != 0) return 0xbeef;
    {
        const BYTE *row = (const BYTE *)d.surface + 2 * (DWORD)d.pitch;
        px = (DWORD)(row[2 * 2] | ((DWORD)row[2 * 2 + 1] << 8));
    }
    surface->vtbl->unlock(surface, NULL);
    return px;
}

static void blend_case(DEV *dev, SURFACE *rt, const char *tag, DWORD clearcolor, DWORD color, DWORD enable, DWORD srcblend, DWORD dstblend) {
    D3DRECT all = {0, 0, 8, 8};
    TLV v[3];
    DWORD got;
    dev->vtbl->set_render_state(dev, D3DRS_ALPHABLENDENABLE, enable);
    dev->vtbl->set_render_state(dev, D3DRS_SRCBLEND, srcblend);
    dev->vtbl->set_render_state(dev, D3DRS_DESTBLEND, dstblend);
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, clearcolor, 0, 0);
    v[0] = vert(F05, F05, color);
    v[1] = vert(F70, F05, color);
    v[2] = vert(F05, F70, color);
    dev->vtbl->begin_scene(dev);
    dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, v, 3, 0);
    dev->vtbl->end_scene(dev);
    got = peek(rt);
    put(tag);
    put("=");
    put_hex(got);
    put("\r\n");
    /* ブレンドを戻す */
    dev->vtbl->set_render_state(dev, D3DRS_ALPHABLENDENABLE, 0);
    dev->vtbl->set_render_state(dev, D3DRS_SRCBLEND, D3DBLEND_ONE);
    dev->vtbl->set_render_state(dev, D3DRS_DESTBLEND, D3DBLEND_ZERO);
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
    DWORD value = 0xaa;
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
    zero_bytes(&desc, sizeof desc);
    desc.size = sizeof desc;
    desc.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    desc.width = 8;
    desc.height = 8;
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
    /* ブレンドの既定値を確かめる */
    hr = dev->vtbl->get_render_state(dev, D3DRS_ALPHABLENDENABLE, &value);
    line("getblend15", (DWORD)hr);
    line("blend15-default", value);
    hr = dev->vtbl->get_render_state(dev, D3DRS_SRCBLEND, &value);
    line("blend19-default", value);
    hr = dev->vtbl->get_render_state(dev, D3DRS_DESTBLEND, &value);
    line("blend20-default", value);
    /* 制御: ブレンド無効ならアルファは落ちて素の色 */
    blend_case(dev, rt, "ctrl-noblend", 0x00646464, 0x80ff0000, 0, D3DBLEND_ONE, D3DBLEND_ZERO);
    /* 半分のアルファの赤を灰の上に: SRCALPHA/INVSRCALPHA */
    blend_case(dev, rt, "half-red-gray", 0x00646464, 0x80ff0000, 1, D3DBLEND_SRCALPHA, D3DBLEND_INVSRCALPHA);
    /* アルファ 255 — ソースそのままのはず */
    blend_case(dev, rt, "full-alpha", 0x00646464, 0xffff0000, 1, D3DBLEND_SRCALPHA, D3DBLEND_INVSRCALPHA);
    /* アルファ 0 — 描画先そのままのはず */
    blend_case(dev, rt, "zero-alpha", 0x00646464, 0x00ff0000, 1, D3DBLEND_SRCALPHA, D3DBLEND_INVSRCALPHA);
    /* 丸めを弾く色の組み合わせ: src=(201,57,33) a=129、dst=(77,201,101) */
    blend_case(dev, rt, "round129", 0x004dc965, 0x81c93921, 1, D3DBLEND_SRCALPHA, D3DBLEND_INVSRCALPHA);
    /* 別の丸め: src=(35,220,17) a=63、dst=(240,18,90) */
    blend_case(dev, rt, "round63", 0x00f0125a, 0x3f23dc11, 1, D3DBLEND_SRCALPHA, D3DBLEND_INVSRCALPHA);
    /* 同じ条件でもう一度描いて全画素を見る — アルファの内挿が位置で変わるか */
    {
        D3DRECT all = {0, 0, 8, 8};
        TLV w[3];
        int x, y;
        DDSURFACEDESC2 d;
        dev->vtbl->set_render_state(dev, D3DRS_ALPHABLENDENABLE, 1);
        dev->vtbl->set_render_state(dev, D3DRS_SRCBLEND, D3DBLEND_SRCALPHA);
        dev->vtbl->set_render_state(dev, D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA);
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0x00f0125a, 0, 0);
        w[0] = vert(F05, F05, 0x3f23dc11);
        w[1] = vert(F70, F05, 0x3f23dc11);
        w[2] = vert(F05, F70, 0x3f23dc11);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, w, 3, 0);
        dev->vtbl->end_scene(dev);
        dev->vtbl->set_render_state(dev, D3DRS_ALPHABLENDENABLE, 0);
        zero_bytes(&d, sizeof d);
        d.size = sizeof d;
        if (rt->vtbl->lock(rt, NULL, &d, 0, NULL) == 0) {
            for (y = 0; y < 8; y++) {
                const BYTE *row = (const BYTE *)d.surface + (DWORD)y * (DWORD)d.pitch;
                put("r63dump ");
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
            rt->vtbl->unlock(rt, NULL);
        }
    }
    /* 加算: ONE/ONE — 飽和するか回るか */
    blend_case(dev, rt, "add-saturate", 0x0064963c, 0xffc83219, 1, D3DBLEND_ONE, D3DBLEND_ONE);
    /* SRCCOLOR/INVSRCCOLOR — 色で変調 */
    blend_case(dev, rt, "srccolor", 0x0080ff80, 0xff804020, 1, D3DBLEND_SRCCOLOR, D3DBLEND_INVSRCCOLOR);
    /* DESTCOLOR/INVDESTCOLOR — 描画先の色で変調 */
    blend_case(dev, rt, "destcolor", 0x00804020, 0xff80ff80, 1, D3DBLEND_DESTCOLOR, D3DBLEND_INVDESTCOLOR);
    /* DESTALPHA — 565 の描画先にアルファは無い。何が起きるか */
    blend_case(dev, rt, "destalpha", 0x00646464, 0xffff0000, 1, D3DBLEND_DESTALPHA, D3DBLEND_INVDESTALPHA);
    /* ZERO/ZERO — 黒になるはず */
    blend_case(dev, rt, "zerozero", 0x00646464, 0xffff0000, 1, D3DBLEND_ZERO, D3DBLEND_ZERO);
    /* SRCALPHASAT (11) — 565 では描画先のアルファが 255 なので min(srcA, 0) = 0 になるはず。
       ソースのアルファ 0x80・dst は ONE で描画先がそのまま残れば掛けた側は 0 */
    blend_case(dev, rt, "satsrc", 0x0064963c, 0x80c83219, 1, 11, D3DBLEND_ONE);
    /* SAT を dst の因子にするとどうなるか */
    blend_case(dev, rt, "satdst", 0x0064963c, 0x80c83219, 1, D3DBLEND_ONE, 11);
    /* BOTHSRCALPHA (12) — src の因子がこれだと dst も連動するか */
    blend_case(dev, rt, "bothsrc", 0x0064963c, 0x40c83219, 1, 12, D3DBLEND_ZERO);
    /* BOTHINVSRCALPHA (13) */
    blend_case(dev, rt, "bothinvsrc", 0x0064963c, 0x40c83219, 1, 13, D3DBLEND_ZERO);
    /* 不正なブレンドの値 */
    hr = dev->vtbl->set_render_state(dev, D3DRS_SRCBLEND, 99);
    line("srcblend99", (DWORD)hr);
    hr = dev->vtbl->set_render_state(dev, D3DRS_SRCBLEND, 0);
    line("srcblend0", (DWORD)hr);
    /* 不正を据えたまま描くとどうなるか */
    dev->vtbl->set_render_state(dev, D3DRS_SRCBLEND, 99);
    blend_case(dev, rt, "blend99draw", 0x00646464, 0x80ff0000, 1, 99, D3DBLEND_INVSRCALPHA);
    ExitProcess(42);
    return 0;
}
