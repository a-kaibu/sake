/*
 * Direct3D 7 のテクスチャのステージのステート (D3D2): SetTextureStageState (35) と
 * GetTextureStageState (34) — 既定値・検査・アドレッシング (wrap/mirror/clamp)・
 * 色の演算 (COLOROP)・フィルタを測る。画素は平坦な uv の小さな三角形で1点ずつ。
 *
 * 出力には実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

#define DDSCAPS_3DDEVICE 0x2000u
#define DDSCAPS_TEXTURE 0x1000u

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
    void *set_render_state;
    void *get_render_state;
    void *begin_state_block;
    void *end_state_block;
    void *pre_load;
    HRESULT(WINAPI *draw_primitive)(DEV *self, DWORD primtype, DWORD fvf, void *vertices, DWORD count, DWORD flags);
    void *draw_indexed_primitive;
    void *set_clip_status;
    void *get_clip_status;
    void *draw_primitive_strided;
    void *draw_indexed_primitive_strided;
    void *draw_primitive_vb;
    void *draw_indexed_primitive_vb;
    void *compute_sphere_visibility;
    HRESULT(WINAPI *get_texture)(DEV *self, DWORD stage, SURFACE **texture);
    HRESULT(WINAPI *set_texture)(DEV *self, DWORD stage, SURFACE *texture);
    HRESULT(WINAPI *get_texture_stage_state)(DEV *self, DWORD stage, DWORD state, DWORD *value);
    HRESULT(WINAPI *set_texture_stage_state)(DEV *self, DWORD stage, DWORD state, DWORD value);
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

#define D3DTSS_COLOROP 1
#define D3DTSS_COLORARG1 2
#define D3DTSS_COLORARG2 3
#define D3DTSS_ALPHAOP 4
#define D3DTSS_ALPHAARG1 5
#define D3DTSS_ALPHAARG2 6
#define D3DTSS_TEXCOORDINDEX 11
#define D3DTSS_ADDRESS 12
#define D3DTSS_ADDRESSU 13
#define D3DTSS_ADDRESSV 14
#define D3DTSS_MAGFILTER 16
#define D3DTSS_MINFILTER 17
#define D3DTSS_MIPFILTER 18

#define D3DTOP_DISABLE 1
#define D3DTOP_SELECTARG1 2
#define D3DTOP_SELECTARG2 3
#define D3DTOP_MODULATE 4
#define D3DTOP_MODULATE2X 5
#define D3DTOP_ADD 7

#define D3DTA_DIFFUSE 0
#define D3DTA_CURRENT 1
#define D3DTA_TEXTURE 2

#define D3DTADDRESS_WRAP 1
#define D3DTADDRESS_MIRROR 2
#define D3DTADDRESS_CLAMP 3

#define D3DTFG_POINT 1
#define D3DTFG_LINEAR 2

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

#define F10 0x3f800000ul  /* 1.0 */
#define F05 0x3f000000ul  /* 0.5 */
#define F70 0x40e00000ul  /* 7.0 */
#define F025 0x3e800000ul /* 0.25 */
#define F0375 0x3ec00000ul /* 0.375 */
#define F13 0x3fa66666ul  /* 1.3 */
#define FN03 0xbe99999aul /* -0.3 */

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

static TLV vert(DWORD x, DWORD y, DWORD color, DWORD tu, DWORD tv) {
    TLV v;
    v.sx = x;
    v.sy = y;
    v.sz = F05;
    v.rhw = F10;
    v.color = color;
    v.specular = 0;
    v.tu = tu;
    v.tv = tv;
    return v;
}

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

static void rt_desc(DDSURFACEDESC2 *d, DWORD width, DWORD height) {
    zero_bytes(d, sizeof *d);
    d->size = sizeof *d;
    d->flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d->width = width;
    d->height = height;
    d->format.size = sizeof d->format;
    d->format.flags = DDPF_RGB;
    d->format.bit_count = 16;
    d->format.red_mask = 0xf800;
    d->format.green_mask = 0x7e0;
    d->format.blue_mask = 0x1f;
    d->caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY | DDSCAPS_3DDEVICE;
}

/* 4x4 のテクスチャ — テクセル (x,y) は青の下位に x+y*4+1 が入るのでどのテクセルか分かる */
static void paint_texture(SURFACE *surface) {
    DDSURFACEDESC2 d;
    HRESULT hr;
    int x, y;
    zero_bytes(&d, sizeof d);
    d.size = sizeof d;
    hr = surface->vtbl->lock(surface, NULL, &d, 0, NULL);
    if (hr != 0) {
        line("texlock", (DWORD)hr);
        return;
    }
    for (y = 0; y < 4; y++)
        for (x = 0; x < 4; x++) {
            BYTE *row = (BYTE *)d.surface + (DWORD)y * (DWORD)d.pitch;
            DWORD texel = ((DWORD)(x * 8 + 2) << 11) | ((DWORD)(y * 16 + 4) << 5) | (DWORD)(x + y * 4 + 1);
            row[x * 2] = (BYTE)(texel & 0xff);
            row[x * 2 + 1] = (BYTE)(texel >> 8);
        }
    surface->vtbl->unlock(surface, NULL);
}

/* 面の中央 (2,2) の画素を読む */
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

/* 平坦な uv の三角形を描き中央の画素を報告する */
static void uv_case(DEV *dev, SURFACE *rt, const char *tag, DWORD tu, DWORD tv) {
    D3DRECT all = {0, 0, 8, 8};
    TLV v[3];
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    v[0] = vert(F05, F05, 0xffffffff, tu, tv);
    v[1] = vert(F70, F05, 0xffffffff, tu, tv);
    v[2] = vert(F05, F70, 0xffffffff, tu, tv);
    dev->vtbl->begin_scene(dev);
    dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, v, 3, 0);
    dev->vtbl->end_scene(dev);
    put(tag);
    put("=");
    put_hex(peek(rt));
    put("\r\n");
}

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    SURFACE *tex;
    DEV *dev;
    DDSURFACEDESC2 desc;
    HRESULT hr;
    DWORD value;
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
    rt_desc(&desc, 8, 8);
    rt = NULL;
    hr = dd7->vtbl->create_surface(dd7, &desc, &rt, NULL);
    line("surface", (DWORD)hr);
    rt_desc(&desc, 4, 4);
    desc.caps.caps = DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY;
    tex = NULL;
    hr = dd7->vtbl->create_surface(dd7, &desc, &tex, NULL);
    line("texsurface", (DWORD)hr);
    dev = NULL;
    hr = d7->vtbl->create_device(d7, &GUID_RGB, rt, &dev);
    line("dev-rgb", (DWORD)hr);
    /* 既定値 — 段 0 */
    value = 0xaa;
    hr = dev->vtbl->get_texture_stage_state(dev, 0, D3DTSS_COLOROP, &value);
    put("def-colorop=");
    put_hex((DWORD)hr);
    put("-");
    put_hex(value);
    put("\r\n");
    value = 0xaa;
    dev->vtbl->get_texture_stage_state(dev, 0, D3DTSS_COLORARG1, &value);
    put("def-colorarg1=");
    put_hex(value);
    put("\r\n");
    value = 0xaa;
    dev->vtbl->get_texture_stage_state(dev, 0, D3DTSS_COLORARG2, &value);
    put("def-colorarg2=");
    put_hex(value);
    put("\r\n");
    value = 0xaa;
    dev->vtbl->get_texture_stage_state(dev, 0, D3DTSS_ALPHAOP, &value);
    put("def-alphaop=");
    put_hex(value);
    put("\r\n");
    value = 0xaa;
    dev->vtbl->get_texture_stage_state(dev, 0, D3DTSS_TEXCOORDINDEX, &value);
    put("def-texcoordindex=");
    put_hex(value);
    put("\r\n");
    value = 0xaa;
    dev->vtbl->get_texture_stage_state(dev, 0, D3DTSS_ADDRESS, &value);
    put("def-address=");
    put_hex(value);
    put("\r\n");
    value = 0xaa;
    dev->vtbl->get_texture_stage_state(dev, 0, D3DTSS_ADDRESSU, &value);
    put("def-addressu=");
    put_hex(value);
    put("\r\n");
    value = 0xaa;
    dev->vtbl->get_texture_stage_state(dev, 0, D3DTSS_ADDRESSV, &value);
    put("def-addressv=");
    put_hex(value);
    put("\r\n");
    value = 0xaa;
    dev->vtbl->get_texture_stage_state(dev, 0, D3DTSS_MAGFILTER, &value);
    put("def-magfilter=");
    put_hex(value);
    put("\r\n");
    value = 0xaa;
    dev->vtbl->get_texture_stage_state(dev, 0, D3DTSS_MINFILTER, &value);
    put("def-minfilter=");
    put_hex(value);
    put("\r\n");
    value = 0xaa;
    dev->vtbl->get_texture_stage_state(dev, 0, D3DTSS_MIPFILTER, &value);
    put("def-mipfilter=");
    put_hex(value);
    put("\r\n");
    /* 段 1 — COLOROP は DISABLE のはず */
    value = 0xaa;
    dev->vtbl->get_texture_stage_state(dev, 1, D3DTSS_COLOROP, &value);
    put("def1-colorop=");
    put_hex(value);
    put("\r\n");
    /* 検査 — 段 99・ステート 99・ステート 0・NULL */
    hr = dev->vtbl->get_texture_stage_state(dev, 99, D3DTSS_COLOROP, &value);
    line("getss-stage99", (DWORD)hr);
    hr = dev->vtbl->get_texture_stage_state(dev, 0, 99, &value);
    line("getss-state99", (DWORD)hr);
    hr = dev->vtbl->get_texture_stage_state(dev, 0, 0, &value);
    line("getss-state0", (DWORD)hr);
    hr = dev->vtbl->set_texture_stage_state(dev, 99, D3DTSS_COLOROP, D3DTOP_DISABLE);
    line("setss-stage99", (DWORD)hr);
    hr = dev->vtbl->set_texture_stage_state(dev, 0, 99, 1);
    line("setss-state99", (DWORD)hr);
    hr = dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_COLOROP, D3DTOP_MODULATE);
    line("setss-ok", (DWORD)hr);
    /* テクスチャを敷く */
    paint_texture(tex);
    dev->vtbl->set_texture(dev, 0, tex);
    /* アドレッシング — 既定 (wrap?) の範囲外 */
    uv_case(dev, rt, "uv-control", F0375, F0375); /* u 0.375*4=1.5 → テクセル x1 付近 */
    uv_case(dev, rt, "uv-u13", F13, F0375);       /* u=1.3: wrap→x1 mirror→x2 clamp→x3 */
    uv_case(dev, rt, "uv-un03", FN03, F0375);     /* u=-0.3: wrap→x2 mirror→x1 clamp→x0 */
    uv_case(dev, rt, "uv-v13", F0375, F13);       /* v 版 */
    /* CLAMP にして同じ uv */
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_ADDRESSU, D3DTADDRESS_CLAMP);
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_ADDRESSV, D3DTADDRESS_CLAMP);
    uv_case(dev, rt, "uvclamp-u13", F13, F0375);
    uv_case(dev, rt, "uvclamp-un03", FN03, F0375);
    uv_case(dev, rt, "uvclamp-ctrl", F0375, F0375);
    /* MIRROR にして同じ uv */
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_ADDRESSU, D3DTADDRESS_MIRROR);
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_ADDRESSV, D3DTADDRESS_MIRROR);
    uv_case(dev, rt, "uvmirror-u13", F13, F0375);
    uv_case(dev, rt, "uvmirror-un03", FN03, F0375);
    /* 戻す */
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_ADDRESSU, D3DTADDRESS_WRAP);
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_ADDRESSV, D3DTADDRESS_WRAP);
    uv_case(dev, rt, "uvwrap-u13", F13, F0375);
    /* ADDRESS (12) のレガシー — 両軸に効くか */
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_ADDRESS, D3DTADDRESS_CLAMP);
    uv_case(dev, rt, "uvlegacy-u13", F13, F13);
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_ADDRESS, D3DTADDRESS_WRAP);
    /* 色の演算 — 白変調の控え */
    uv_case(dev, rt, "op-modulate", F0375, F0375);
    /* SELECTARG1 — テクスチャそのまま */
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_COLOROP, D3DTOP_SELECTARG1);
    uv_case(dev, rt, "op-selectarg1", F0375, F0375);
    /* SELECTARG2 — 頂点の色 (白) */
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_COLOROP, D3DTOP_SELECTARG2);
    uv_case(dev, rt, "op-selectarg2", F0375, F0375);
    /* DISABLE — 頂点の色? */
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_COLOROP, D3DTOP_DISABLE);
    uv_case(dev, rt, "op-disable", F0375, F0375);
    /* MODULATE2X */
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_COLOROP, D3DTOP_MODULATE2X);
    uv_case(dev, rt, "op-modulate2x", F0375, F0375);
    /* ADD */
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_COLOROP, D3DTOP_ADD);
    uv_case(dev, rt, "op-add", F0375, F0375);
    /* 頂点の色を赤の半分にして MODULATE — 変調の効きを確認 */
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_COLOROP, D3DTOP_MODULATE);
    {
        D3DRECT all = {0, 0, 8, 8};
        TLV v[3];
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        v[0] = vert(F05, F05, 0xff800000, F0375, F0375);
        v[1] = vert(F70, F05, 0xff800000, F0375, F0375);
        v[2] = vert(F05, F70, 0xff800000, F0375, F0375);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, v, 3, 0);
        dev->vtbl->end_scene(dev);
        put("op-redmod=");
        put_hex(peek(rt));
        put("\r\n");
    }
    /* フィルタ — 線形。テクセル x1 (中心 0.375) と x2 (中心 0.625) のちょうど真ん中 u=0.5 */
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_MAGFILTER, D3DTFG_LINEAR);
    uv_case(dev, rt, "filter-lin-half", F05, F0375);
    uv_case(dev, rt, "filter-lin-center", F0375, F0375);
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_MAGFILTER, D3DTFG_POINT);
    uv_case(dev, rt, "filter-point-half", F05, F0375);
    ExitProcess(42);
    return 0;
}
