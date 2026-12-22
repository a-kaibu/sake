/*
 * Direct3D 7 の 32 ビットのテクスチャとアルファのパイプライン (D3D2):
 * A8R8G8B8 のテクスチャを作り、画素のアルファがテクスチャと拡散色のどちらから
 * 来るか (ALPHAOP は既定で SELECTARG1) と、アルファのあるテクセルの変調・
 * アルファテスト・ブレンドとの相互作用を測る。
 *
 * 出力には実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

#define DDSCAPS_3DDEVICE 0x2000u
#define DDSCAPS_TEXTURE 0x1000u
#define DDPF_ALPHAPIXELS 0x1u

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
    HRESULT(WINAPI *set_render_state)(DEV *self, DWORD state, DWORD value);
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
    void *get_texture;
    HRESULT(WINAPI *set_texture)(DEV *self, DWORD stage, SURFACE *texture);
    void *get_texture_stage_state;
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

#define D3DRS_ALPHATESTENABLE 15
#define D3DRS_SRCBLEND 19
#define D3DRS_DESTBLEND 20
#define D3DRS_ALPHAREF 24
#define D3DRS_ALPHAFUNC 25
#define D3DRS_ALPHABLENDENABLE 27

#define D3DCMP_GREATER 5
#define D3DCMP_ALWAYS 8
#define D3DBLEND_SRCALPHA 5
#define D3DBLEND_INVSRCALPHA 6

#define D3DTSS_ALPHAOP 4
#define D3DTOP_SELECTARG2 3
#define D3DTOP_MODULATE 4

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

#define F10 0x3f800000ul
#define F05 0x3f000000ul
#define F70 0x40e00000ul
#define F0375 0x3ec00000ul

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

/* 平坦な uv の三角形を拡散色 color で描き中央の画素を報告する */
static void uv_case(DEV *dev, SURFACE *rt, const char *tag, DWORD color, DWORD tu, DWORD tv) {
    D3DRECT all = {0, 0, 8, 8};
    TLV v[3];
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    v[0] = vert(F05, F05, color, tu, tv);
    v[1] = vert(F70, F05, color, tu, tv);
    v[2] = vert(F05, F70, color, tu, tv);
    dev->vtbl->begin_scene(dev);
    dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, v, 3, 0);
    dev->vtbl->end_scene(dev);
    put(tag);
    put("=");
    put_hex(peek(rt));
    put("\r\n");
}

void entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    SURFACE *tex;
    DEV *dev;
    DDSURFACEDESC2 desc;
    HRESULT hr;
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
    /* 32 ビットのテクスチャ — A8R8G8B8 */
    rt_desc(&desc, 4, 4);
    desc.format.bit_count = 32;
    desc.format.red_mask = 0x00ff0000;
    desc.format.green_mask = 0x0000ff00;
    desc.format.blue_mask = 0x000000ff;
    desc.format.flags = DDPF_RGB | DDPF_ALPHAPIXELS;
    desc.format.alpha_mask = 0xff000000;
    desc.caps.caps = DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY;
    tex = NULL;
    hr = dd7->vtbl->create_surface(dd7, &desc, &tex, NULL);
    line("tex32surface", (DWORD)hr);
    dev = NULL;
    hr = d7->vtbl->create_device(d7, &GUID_RGB, rt, &dev);
    line("dev-rgb", (DWORD)hr);
    if (tex == NULL) {
        /* 作れなければここで終わる — それも測定 */
        line("no-tex32", 1);
        ExitProcess(42);
        ExitProcess(0);
    }
    /* テクセル (1,1) に色を敷く: アルファ 200・赤 100・緑 150・青 50。他は 0 */
    {
        DDSURFACEDESC2 d;
        int x, y;
        zero_bytes(&d, sizeof d);
        d.size = sizeof d;
        hr = tex->vtbl->lock(tex, NULL, &d, 0, NULL);
        line("texlock", (DWORD)hr);
        if (hr == 0) {
            for (y = 0; y < 4; y++)
                for (x = 0; x < 4; x++) {
                    BYTE *row = (BYTE *)d.surface + (DWORD)y * (DWORD)d.pitch;
                    DWORD texel = 0;
                    if (x == 1 && y == 1) texel = (200ul << 24) | (100ul << 16) | (150ul << 8) | 50ul;
                    row[x * 4] = (BYTE)(texel & 0xff);
                    row[x * 4 + 1] = (BYTE)((texel >> 8) & 0xff);
                    row[x * 4 + 2] = (BYTE)((texel >> 16) & 0xff);
                    row[x * 4 + 3] = (BYTE)((texel >> 24) & 0xff);
                }
            tex->vtbl->unlock(tex, NULL);
        }
    }
    dev->vtbl->set_texture(dev, 0, tex);
    /* 白の不透明の拡散色で変調 — 色の写り方 */
    uv_case(dev, rt, "mod-white", 0xffffffff, F0375, F0375);
    /* アルファテスト: 拡散色のアルファ 0・テクセルのアルファ 200。
       テクスチャから来るなら灯る (200 > 0)、拡散色からなら灯らない */
    dev->vtbl->set_render_state(dev, D3DRS_ALPHATESTENABLE, 1);
    dev->vtbl->set_render_state(dev, D3DRS_ALPHAFUNC, D3DCMP_GREATER);
    dev->vtbl->set_render_state(dev, D3DRS_ALPHAREF, 0);
    uv_case(dev, rt, "atest-diff0", 0x00ffffff, F0375, F0375);
    /* 逆: 拡散色のアルファ 255・参照 100。テクスチャからなら 200 > 100 で灯る */
    dev->vtbl->set_render_state(dev, D3DRS_ALPHAREF, 100);
    uv_case(dev, rt, "atest-ref100", 0xffffffff, F0375, F0375);
    /* 参照 250 — テクスチャからなら 200 < 250 で灯らない */
    dev->vtbl->set_render_state(dev, D3DRS_ALPHAREF, 250);
    uv_case(dev, rt, "atest-ref250", 0xffffffff, F0375, F0375);
    dev->vtbl->set_render_state(dev, D3DRS_ALPHATESTENABLE, 0);
    dev->vtbl->set_render_state(dev, D3DRS_ALPHAREF, 0);
    /* ブレンド SRCALPHA/INVSRCALPHA — アルファはテクスチャから来るか。
       描画先を灰色 (128) にして、テクセルのアルファ 200 で混ぜる */
    dev->vtbl->set_render_state(dev, D3DRS_ALPHABLENDENABLE, 1);
    dev->vtbl->set_render_state(dev, D3DRS_SRCBLEND, D3DBLEND_SRCALPHA);
    dev->vtbl->set_render_state(dev, D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA);
    {
        D3DRECT all = {0, 0, 8, 8};
        TLV v[3];
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0x00808080, 0, 0);
        v[0] = vert(F05, F05, 0xffffffff, F0375, F0375);
        v[1] = vert(F70, F05, 0xffffffff, F0375, F0375);
        v[2] = vert(F05, F70, 0xffffffff, F0375, F0375);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, v, 3, 0);
        dev->vtbl->end_scene(dev);
        put("blend-texalpha=");
        put_hex(peek(rt));
        put("\r\n");
    }
    /* ALPHAOP を SELECTARG2 (拡散色) に変えるとブレンドはどう変わるか。
       拡散色のアルファは 255 — テクスチャのアルファ 200 との違いで判別できる */
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_ALPHAOP, D3DTOP_SELECTARG2);
    {
        D3DRECT all = {0, 0, 8, 8};
        TLV v[3];
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0x00808080, 0, 0);
        v[0] = vert(F05, F05, 0xffffffff, F0375, F0375);
        v[1] = vert(F70, F05, 0xffffffff, F0375, F0375);
        v[2] = vert(F05, F70, 0xffffffff, F0375, F0375);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, v, 3, 0);
        dev->vtbl->end_scene(dev);
        put("blend-alphaarg2=");
        put_hex(peek(rt));
        put("\r\n");
    }
    /* ALPHAOP を MODULATE に — テクスチャのアルファ × 拡散色のアルファ (白 = 255) */
    dev->vtbl->set_texture_stage_state(dev, 0, D3DTSS_ALPHAOP, D3DTOP_MODULATE);
    {
        D3DRECT all = {0, 0, 8, 8};
        TLV v[3];
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0x00808080, 0, 0);
        /* 拡散色のアルファを 100 に — 200×100>>8 = 78 あたりが効くはず */
        v[0] = vert(F05, F05, 0x64ffffff, F0375, F0375);
        v[1] = vert(F70, F05, 0x64ffffff, F0375, F0375);
        v[2] = vert(F05, F70, 0x64ffffff, F0375, F0375);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, v, 3, 0);
        dev->vtbl->end_scene(dev);
        put("blend-alphamod=");
        put_hex(peek(rt));
        put("\r\n");
    }
    ExitProcess(42);
    ExitProcess(0);
}
