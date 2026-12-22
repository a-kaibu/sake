/*
 * Direct3D 7 のテクスチャのカラーキー (D3D2): COLORKEYENABLE (ステート 41) と
 * 面の SetColorKey で、キーに合うテクセルが透けるかを測る。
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
    HRESULT(WINAPI *set_render_state)(DEV *self, DWORD state, DWORD value);
    HRESULT(WINAPI *get_render_state)(DEV *self, DWORD state, DWORD *value);
    void *begin_state_block;
    void *end_state_block;
    void *pre_load;
    HRESULT(WINAPI *draw_primitive)(DEV *self, DWORD primtype, DWORD fvf, void *verts, DWORD count, DWORD flags);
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
    void *set_texture_stage_state;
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

#define F10 0x3f800000ul
#define F05 0x3f000000ul
#define F80 0x41000000ul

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

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

/* 全面を覆う三角形 — uv は (0,0) から (1,1) までで、テクセルと画素が一対一に近い */
static void quad(TLV *verts) {
    DWORD i;
    static const DWORD pos[6][2] = {
        {0, 0}, {F80, 0}, {0, F80},
        {0, F80}, {F80, 0}, {F80, F80},
    };
    static const DWORD uv[6][2] = {
        {0, 0}, {F10, 0}, {0, F10},
        {0, F10}, {F10, 0}, {F10, F10},
    };
    for (i = 0; i < 6; i++) {
        verts[i].sx = pos[i][0];
        verts[i].sy = pos[i][1];
        verts[i].sz = F05;
        verts[i].rhw = F10;
        verts[i].color = 0xffffffff;
        verts[i].specular = 0;
        verts[i].tu = uv[i][0];
        verts[i].tv = uv[i][1];
    }
}

static DWORD peek(SURFACE *surface, DWORD x, DWORD y) {
    DDSURFACEDESC2 d;
    HRESULT hr;
    DWORD px = 0xdead;
    zero_bytes(&d, sizeof d);
    d.size = sizeof d;
    hr = surface->vtbl->lock(surface, NULL, &d, 0, NULL);
    if (hr != 0) return 0xbeef;
    {
        const BYTE *row = (const BYTE *)d.surface + y * (DWORD)d.pitch;
        px = (DWORD)(row[x * 2] | ((DWORD)row[x * 2 + 1] << 8));
    }
    surface->vtbl->unlock(surface, NULL);
    return px;
}

static SURFACE *make_texture(DD *dd7, DWORD w, DWORD h) {
    DDSURFACEDESC2 desc;
    SURFACE *tex = NULL;
    HRESULT hr;
    zero_bytes(&desc, sizeof desc);
    desc.size = sizeof desc;
    desc.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    desc.width = w;
    desc.height = h;
    desc.format.size = sizeof desc.format;
    desc.format.flags = DDPF_RGB;
    desc.format.bit_count = 16;
    desc.format.red_mask = 0xf800;
    desc.format.green_mask = 0x7e0;
    desc.format.blue_mask = 0x1f;
    desc.caps.caps = DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY;
    hr = dd7->vtbl->create_surface(dd7, &desc, &tex, NULL);
    if (hr != 0) return NULL;
    return tex;
}

/* テクセルを書く — 左半分を赤 (0xf800)、右半分を緑 (0x07e0) に */
static void fill_texture(SURFACE *tex) {
    DDSURFACEDESC2 d;
    HRESULT hr;
    DWORD x;
    DWORD y;
    zero_bytes(&d, sizeof d);
    d.size = sizeof d;
    hr = tex->vtbl->lock(tex, NULL, &d, 0, NULL);
    if (hr != 0) return;
    for (y = 0; y < 4; y++) {
        BYTE *row = (BYTE *)d.surface + y * (DWORD)d.pitch;
        for (x = 0; x < 4; x++) {
            DWORD px = x < 2 ? 0xf800 : 0x07e0;
            row[x * 2] = (BYTE)(px & 0xff);
            row[x * 2 + 1] = (BYTE)(px >> 8);
        }
    }
    tex->vtbl->unlock(tex, NULL);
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
    TLV verts[6];
    DDCOLORKEY key;
    DWORD value;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    m = LoadLibraryA("ddraw.dll");
    createex = (void *)GetProcAddress(m, "DirectDrawCreateEx");
    dd7 = NULL;
    createex(NULL, (void **)&dd7, &IID_DD7, NULL);
    dd7->vtbl->set_cooperative_level(dd7, NULL, 8);
    d7 = NULL;
    dd7->vtbl->query_interface(dd7, &IID_D3D7, (void **)&d7);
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
    dd7->vtbl->create_surface(dd7, &desc, &rt, NULL);
    dev = NULL;
    hr = d7->vtbl->create_device(d7, &GUID_RGB, rt, &dev);
    line("dev", (DWORD)hr);
    /* ステート 41 の既定値 */
    value = 0xaa;
    hr = dev->vtbl->get_render_state(dev, 41, &value);
    put("rs41-default=");
    put_hex((DWORD)hr);
    put("-v");
    put_hex(value);
    put("\r\n");
    /* テクスチャ — 左半分が赤・右半分が緑 */
    tex = make_texture(dd7, 4, 4);
    line("tex-nonnull", tex != NULL ? 1 : 0);
    if (tex == NULL) {
        ExitProcess(42);
        ExitProcess(0);
    }
    fill_texture(tex);
    quad(verts);
    /* キーなしで描く — x1 (左=赤の列) と x5 (右=緑の列) */
    {
        D3DRECT all = {0, 0, 8, 8};
        dev->vtbl->set_texture(dev, 0, tex);
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, verts, 6, 0);
        dev->vtbl->end_scene(dev);
        put("nokey-left=");
        put_hex(peek(rt, 1, 4));
        put("-right");
        put_hex(peek(rt, 5, 4));
        put("\r\n");
    }
    /* キーを据える — 緑 (0x07e0) */
    key.low = 0x07e0;
    key.high = 0x07e0;
    hr = tex->vtbl->set_color_key(tex, DDCKEY_SRCBLT, &key);
    line("setkey", (DWORD)hr);
    /* キー付きで COLORKEYENABLE なし — 変わるか */
    {
        D3DRECT all = {0, 0, 8, 8};
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, verts, 6, 0);
        dev->vtbl->end_scene(dev);
        put("keyoff-left=");
        put_hex(peek(rt, 1, 4));
        put("-right");
        put_hex(peek(rt, 5, 4));
        put("\r\n");
    }
    /* COLORKEYENABLE (41) を 1 に — 緑が透けるはず */
    hr = dev->vtbl->set_render_state(dev, 41, 1);
    line("rs41-on", (DWORD)hr);
    {
        D3DRECT all = {0, 0, 8, 8};
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0x1234, 0, 0);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, verts, 6, 0);
        dev->vtbl->end_scene(dev);
        put("keyon-left=");
        put_hex(peek(rt, 1, 4));
        put("-right");
        put_hex(peek(rt, 5, 4));
        put("\r\n");
    }
    /* 合わないキー (青 0x001f) では何も透けないか */
    key.low = 0x001f;
    key.high = 0x001f;
    tex->vtbl->set_color_key(tex, DDCKEY_SRCBLT, &key);
    {
        D3DRECT all = {0, 0, 8, 8};
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0x1234, 0, 0);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, verts, 6, 0);
        dev->vtbl->end_scene(dev);
        put("keyblue-left=");
        put_hex(peek(rt, 1, 4));
        put("-right");
        put_hex(peek(rt, 5, 4));
        put("\r\n");
    }
    /* 範囲のキー — low から high までの幅があるか (緑を含む範囲) */
    key.low = 0x0700;
    key.high = 0x07ff;
    tex->vtbl->set_color_key(tex, DDCKEY_SRCBLT, &key);
    {
        D3DRECT all = {0, 0, 8, 8};
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0x1234, 0, 0);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, verts, 6, 0);
        dev->vtbl->end_scene(dev);
        put("keyrange-left=");
        put_hex(peek(rt, 1, 4));
        put("-right");
        put_hex(peek(rt, 5, 4));
        put("\r\n");
    }
    /* low だけ合うキー — high は大きく外す */
    key.low = 0x07e0;
    key.high = 0xffff;
    tex->vtbl->set_color_key(tex, DDCKEY_SRCBLT, &key);
    {
        D3DRECT all = {0, 0, 8, 8};
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0x1234, 0, 0);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, verts, 6, 0);
        dev->vtbl->end_scene(dev);
        put("keylow-left=");
        put_hex(peek(rt, 1, 4));
        put("-right");
        put_hex(peek(rt, 5, 4));
        put("\r\n");
    }
    ExitProcess(42);
    ExitProcess(0);
}
