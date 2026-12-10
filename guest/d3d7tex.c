/*
 * Direct3D 7 のテクスチャ (D3D2): DDSCAPS_TEXTURE の面を作り、SetTexture の検査と
 * 往復、テクスチャのある三角形の画素を測る。2x2 のテクスチャに色を敷き、UV の
 * 写し方・点の取り方を画素ダンプで確かめる。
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

/* DrawPrimitive (25) と GetTexture (34)・SetTexture (35) まで位置合わせ。 */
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

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

#define F10 0x3f800000ul  /* 1.0 */
#define F05 0x3f000000ul  /* 0.5 */
#define F20 0x40000000ul  /* 2.0 */
#define F40 0x40800000ul  /* 4.0 */
#define F60 0x40c00000ul  /* 6.0 */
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

static void tex_desc(DDSURFACEDESC2 *d, DWORD width, DWORD height) {
    rt_desc(d, width, height);
    d->caps.caps = DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY;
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

/* テクスチャに 2x2 の色を敷く: 左上は赤、右上は緑、左下は青、右下は白 (565) */
static void paint_texture(SURFACE *tex) {
    DDSURFACEDESC2 d;
    HRESULT hr;
    zero_bytes(&d, sizeof d);
    d.size = sizeof d;
    hr = tex->vtbl->lock(tex, NULL, &d, 0, NULL);
    line("texlock", (DWORD)hr);
    if (hr != 0) return;
    {
        BYTE *row0 = (BYTE *)d.surface;
        BYTE *row1 = row0 + (DWORD)d.pitch;
        /* 565: 赤 0xf800、緑 0x07e0、青 0x001f、白 0xffff */
        row0[0] = 0x00; row0[1] = 0xf8;
        row0[2] = 0xe0; row0[3] = 0x07;
        row1[0] = 0x1f; row1[1] = 0x00;
        row1[2] = 0xff; row1[3] = 0xff;
    }
    tex->vtbl->unlock(tex, NULL);
}

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    SURFACE *tex;
    SURFACE *back;
    DEV *dev;
    DDSURFACEDESC2 desc;
    HRESULT hr;
    TLV v[3];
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
    /* テクスチャの面を作る */
    tex_desc(&desc, 2, 2);
    tex = NULL;
    hr = dd7->vtbl->create_surface(dd7, &desc, &tex, NULL);
    line("texsurface", (DWORD)hr);
    dev = NULL;
    hr = d7->vtbl->create_device(d7, &GUID_RGB, rt, &dev);
    line("dev-rgb", (DWORD)hr);
    /* 既定のテクスチャ (無いはず) */
    back = NULL;
    hr = dev->vtbl->get_texture(dev, 0, &back);
    line("gettex-default", (DWORD)hr);
    line("gettex-null", back == NULL ? 1 : 0);
    /* SetTexture の検査 */
    hr = dev->vtbl->set_texture(dev, 0, NULL);
    line("settex-null", (DWORD)hr);
    hr = dev->vtbl->set_texture(dev, 0, rt);
    line("settex-nontexture", (DWORD)hr);
    hr = dev->vtbl->set_texture(dev, 99, tex);
    line("settex-stage99", (DWORD)hr);
    hr = dev->vtbl->set_texture(dev, 0, tex);
    line("settex-ok", (DWORD)hr);
    back = NULL;
    hr = dev->vtbl->get_texture(dev, 0, &back);
    line("gettex", (DWORD)hr);
    line("gettex-is-tex", back == tex ? 1 : 0);
    /* テクスチャを敷く */
    paint_texture(tex);
    /* UV が (0,0)-(1,1) の三角形 — 画面いっぱい。反時計回り */
    {
        D3DRECT all = {0, 0, 8, 8};
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        v[0] = vert(F05, F05, 0xffffffff, 0, 0);           /* 左上 — uv (0,0) */
        v[1] = vert(F70, F05, 0xffffffff, F10, 0);   /* 右上 — uv (1,0) (x=7) */
        v[2] = vert(F05, F70, 0xffffffff, 0, F10);   /* 左下 — uv (0,1) (y=7) */
        hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, v, 3, 0);
        dev->vtbl->end_scene(dev);
        line("draw-tex", (DWORD)hr);
        dump(rt, "texfull");
    }
    /* テクスチャを外して描く — 頂点の色に戻るはず */
    dev->vtbl->set_texture(dev, 0, NULL);
    {
        D3DRECT all = {0, 0, 8, 8};
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        v[0] = vert(F05, F05, 0xffffffff, 0, 0);
        v[1] = vert(F70, F05, 0xffffffff, F10, 0);
        v[2] = vert(F05, F70, 0xffffffff, 0, F10);
        hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, v, 3, 0);
        dev->vtbl->end_scene(dev);
        line("draw-notex", (DWORD)hr);
        dump(rt, "notex");
    }
    ExitProcess(42);
    return 0;
}
