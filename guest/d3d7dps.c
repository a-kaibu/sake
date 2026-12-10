/*
 * Direct3D 7 の strided の描画: DrawPrimitiveStrided・DrawIndexedPrimitiveStrided が
 * 平らな頂点の DrawPrimitive と同じ画素を出すか、ストライドの効き、検査を測る。
 *
 * 出力には実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

#define DDSCAPS_3DDEVICE 0x2000u
#define DDSCAPS_SYSTEMMEMORY 0x800u
#define D3DCLEAR_TARGET 0x1
#define D3DPT_TRIANGLELIST 4
#define D3DFVF_TLVERTEX 0x1c4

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
    void *get_caps;
    void *enum_texture_formats;
    HRESULT(WINAPI *begin_scene)(DEV *self);
    HRESULT(WINAPI *end_scene)(DEV *self);
    void *get_direct3d;
    void *set_render_target;
    void *get_render_target;
    HRESULT(WINAPI *clear)(DEV *self, DWORD count, void *rects, DWORD flags, DWORD color, DWORD z, DWORD stencil);
    HRESULT(WINAPI *set_transform)(DEV *self, DWORD which, void *matrix);
    void *get_transform;
    HRESULT(WINAPI *set_viewport)(DEV *self, void *vp);
    void *multiply_transform;
    void *get_viewport;
    void *set_material;
    void *get_material;
    void *set_light;
    void *get_light;
    HRESULT(WINAPI *set_render_state)(DEV *self, DWORD state, DWORD value);
    void *get_render_state;
    void *begin_state_block;
    void *end_state_block;
    void *pre_load;
    HRESULT(WINAPI *draw_primitive)(DEV *self, DWORD primtype, DWORD fvf, void *vertices, DWORD count, DWORD flags);
    void *draw_indexed_primitive;
    void *set_clip_status;
    void *get_clip_status;
    HRESULT(WINAPI *draw_primitive_strided)(DEV *self, DWORD primtype, DWORD fvf, void *data, DWORD count, DWORD flags);
    HRESULT(WINAPI *draw_indexed_primitive_strided)(DEV *self, DWORD primtype, DWORD fvf, void *data, DWORD count, void *indices, DWORD index_count, DWORD flags);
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

typedef struct {
    void *ptr;
    DWORD stride;
} STRIDEPAIR;

/* D3DDRAWPRIMITIVESTRIDEDDATA — 12 組: 位置・法線・diffuse・specular・テクスチャ 0-7。 */
typedef struct {
    STRIDEPAIR position;
    STRIDEPAIR normal;
    STRIDEPAIR diffuse;
    STRIDEPAIR specular;
    STRIDEPAIR tex[8];
} STRIDED;

#define F05 0x3f000000ul
#define F10 0x3f800000ul
#define F25 0x40200000ul
#define F45 0x40900000ul
#define F70 0x40e00000ul
#define F75 0x40f00000ul

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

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

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    DEV *dev;
    HRESULT hr;
    D3DRECT all = {0, 0, 8, 8};
    TLV flat[3];
    DWORD pos[12];
    DWORD col[3];
    DWORD poswide[24];
    STRIDED sd;
    WORD idx[3];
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
    rt = render_target(dd7);
    dev = NULL;
    hr = d7->vtbl->create_device(d7, &GUID_RGB, rt, &dev);
    line("dev", (DWORD)hr);

    /* 三角形の3頂点 — (1,1)-(6,1)-(1,6) の赤系 */
    flat[0] = vert(F10, F10, 0x00ff0000);
    flat[1] = vert(0x40c00000, F10, 0x00ff0000);
    flat[2] = vert(F10, 0x40c00000, 0x00ff0000);

    /* 基線 — 平らな DrawPrimitive */
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    dev->vtbl->begin_scene(dev);
    line("dp", (DWORD)dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, flat, 3, 0));
    dev->vtbl->end_scene(dev);
    dump(rt, "flat");

    /* strided — 位置だけの配列 (x y z rhw の4 float) と色だけの配列に分ける */
    pos[0] = F10; pos[1] = F10; pos[2] = F05; pos[3] = F10;
    pos[4] = 0x40c00000; pos[5] = F10; pos[6] = F05; pos[7] = F10;
    pos[8] = F10; pos[9] = 0x40c00000; pos[10] = F05; pos[11] = F10;
    col[0] = 0x00ff0000;
    col[1] = 0x00ff0000;
    col[2] = 0x00ff0000;
    zero_bytes(&sd, sizeof sd);
    sd.position.ptr = pos;
    sd.position.stride = 16;
    sd.diffuse.ptr = col;
    sd.diffuse.stride = 4;
    sd.specular.ptr = col;
    sd.specular.stride = 4;
    sd.tex[0].ptr = pos;
    sd.tex[0].stride = 16;
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    dev->vtbl->begin_scene(dev);
    line("dps", (DWORD)dev->vtbl->draw_primitive_strided(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, &sd, 3, 0));
    dev->vtbl->end_scene(dev);
    dump(rt, "strided");

    /* ストライドを倍に開けた位置 — 間に番兵を挟む */
    poswide[0] = F10; poswide[1] = F10; poswide[2] = F05; poswide[3] = F10;
    poswide[4] = 0xdead; poswide[5] = 0xdead; poswide[6] = 0xdead; poswide[7] = 0xdead;
    poswide[8] = 0x40c00000; poswide[9] = F10; poswide[10] = F05; poswide[11] = F10;
    poswide[12] = 0xdead; poswide[13] = 0xdead; poswide[14] = 0xdead; poswide[15] = 0xdead;
    poswide[16] = F10; poswide[17] = 0x40c00000; poswide[18] = F05; poswide[19] = F10;
    sd.position.ptr = poswide;
    sd.position.stride = 32;
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    dev->vtbl->begin_scene(dev);
    line("dps-wide", (DWORD)dev->vtbl->draw_primitive_strided(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, &sd, 3, 0));
    dev->vtbl->end_scene(dev);
    dump(rt, "wide");

    /* indexed strided — 逆順の index で同じ三角形 */
    sd.position.ptr = pos;
    sd.position.stride = 16;
    idx[0] = 2;
    idx[1] = 1;
    idx[2] = 0;
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    dev->vtbl->begin_scene(dev);
    line("dips", (DWORD)dev->vtbl->draw_indexed_primitive_strided(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, &sd, 3, idx, 3, 0));
    dev->vtbl->end_scene(dev);
    dump(rt, "indexed");

    /* 未変換の XYZ — ビューポートと単位行列を用意してクリップ空間の三角形を描く */
    {
        DWORD m[16];
        DWORD vp[8];
        DWORD xyz[9];
        DWORD norm[9];
        int i;
        zero_bytes(m, sizeof m);
        m[0] = F10;
        m[5] = F10;
        m[10] = F10;
        m[15] = F10;
        vp[0] = 0; vp[1] = 0; vp[2] = 8; vp[3] = 8; vp[4] = 0; vp[5] = F10; vp[6] = 0; vp[7] = 0;
        line("vp-set", (DWORD)dev->vtbl->set_viewport(dev, vp));
        line("xform-w", (DWORD)dev->vtbl->set_transform(dev, 2, m));
        line("xform-v", (DWORD)dev->vtbl->set_transform(dev, 1, m));
        line("xform-p", (DWORD)dev->vtbl->set_transform(dev, 3, m));
        /* クリップ空間の三角形 — (-0.5,-0.5) (0.5,-0.5) (-0.5,0.5)、z=0.5 */
        xyz[0] = 0xbf000000; xyz[1] = 0xbf000000; xyz[2] = F05;
        xyz[3] = 0xbf000000; xyz[4] = F05;        xyz[5] = F05;
        xyz[6] = F05;        xyz[7] = 0xbf000000; xyz[8] = F05;
        for (i = 0; i < 9; i = i + 1) norm[i] = 0;
        zero_bytes(&sd, sizeof sd);
        sd.position.ptr = xyz;
        sd.position.stride = 12;
        sd.diffuse.ptr = col;
        sd.diffuse.stride = 4;
        col[0] = 0xffff0000; col[1] = 0xffff0000; col[2] = 0xffff0000;
        line("rs-lightoff", (DWORD)dev->vtbl->set_render_state(dev, 137, 0));
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        line("dps-xyz", (DWORD)dev->vtbl->draw_primitive_strided(dev, D3DPT_TRIANGLELIST, 0x42, &sd, 3, 0));
        dev->vtbl->end_scene(dev);
        dump(rt, "xyz");
        /* FVF 0x52 = XYZ|NORMAL|DIFFUSE — normal の配列が NULL だと? */
        dev->vtbl->begin_scene(dev);
        line("dps-nonorm", (DWORD)dev->vtbl->draw_primitive_strided(dev, D3DPT_TRIANGLELIST, 0x52, &sd, 3, 0));
        dev->vtbl->end_scene(dev);
        /* normal を埋めると */
        sd.normal.ptr = norm;
        sd.normal.stride = 12;
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        line("dps-norm", (DWORD)dev->vtbl->draw_primitive_strided(dev, D3DPT_TRIANGLELIST, 0x52, &sd, 3, 0));
        dev->vtbl->end_scene(dev);
        dump(rt, "norm");
        /* indexed XYZ — 逆順 */
        idx[0] = 2;
        idx[1] = 1;
        idx[2] = 0;
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        line("dips-xyz", (DWORD)dev->vtbl->draw_indexed_primitive_strided(dev, D3DPT_TRIANGLELIST, 0x42, &sd, 3, idx, 3, 0));
        dev->vtbl->end_scene(dev);
        dump(rt, "xyzidx");
        /* カリングの向き — 同じ頂点を NONE/CW/CCW で描く */
        dev->vtbl->set_render_state(dev, 22, 1);
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        line("dps-cullnone", (DWORD)dev->vtbl->draw_primitive_strided(dev, D3DPT_TRIANGLELIST, 0x42, &sd, 3, 0));
        dev->vtbl->end_scene(dev);
        dump(rt, "cullnone");
        dev->vtbl->set_render_state(dev, 22, 2);
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        line("dps-cullcw", (DWORD)dev->vtbl->draw_primitive_strided(dev, D3DPT_TRIANGLELIST, 0x42, &sd, 3, 0));
        dev->vtbl->end_scene(dev);
        dump(rt, "cullcw");
        dev->vtbl->set_render_state(dev, 22, 3);
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        line("dps-cullccw", (DWORD)dev->vtbl->draw_primitive_strided(dev, D3DPT_TRIANGLELIST, 0x42, &sd, 3, 0));
        dev->vtbl->end_scene(dev);
        dump(rt, "cullccw");
        /* 不正な primtype — XYZ FVF で (TLVERTEX と切り分ける) */
        dev->vtbl->begin_scene(dev);
        line("dps-badprim-xyz", (DWORD)dev->vtbl->draw_primitive_strided(dev, 99, 0x42, &sd, 3, 0));
        dev->vtbl->end_scene(dev);
        /* シーンの外 — XYZ FVF で */
        line("dps-noscene-xyz", (DWORD)dev->vtbl->draw_primitive_strided(dev, D3DPT_TRIANGLELIST, 0x42, &sd, 3, 0));
    }
    /* 検査 — 不正な primtype と、シーンの外 */
    dev->vtbl->begin_scene(dev);
    line("dps-badprim", (DWORD)dev->vtbl->draw_primitive_strided(dev, 99, D3DFVF_TLVERTEX, &sd, 3, 0));
    line("dp-badprim", (DWORD)dev->vtbl->draw_primitive(dev, 99, D3DFVF_TLVERTEX, flat, 3, 0));
    dev->vtbl->end_scene(dev);
    line("dps-noscene", (DWORD)dev->vtbl->draw_primitive_strided(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, &sd, 3, 0));
    line("dp-noscene", (DWORD)dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, flat, 3, 0));
    /* count 0 */
    dev->vtbl->begin_scene(dev);
    line("dps-zero", (DWORD)dev->vtbl->draw_primitive_strided(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, &sd, 0, 0));
    dev->vtbl->end_scene(dev);
    (void)rt;
    ExitProcess(42);
    return 42;
}
