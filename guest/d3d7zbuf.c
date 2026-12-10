/*
 * Direct3D 7 の z バッファ: 深度面の作成と貼り付け、深度テストの規則を測る。
 *
 * 出力には実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

#define DDSCAPS_3DDEVICE 0x2000u
#define DDSCAPS_ZBUFFER 0x20000u
#define DDPF_ZBUFFER 0x400u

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
    HRESULT(WINAPI *enum_zbuffer_formats)(D7 *self, const GUID *guid, void *cb, void *ctx);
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
    HRESULT(WINAPI *set_transform)(DEV *self, DWORD state, void *matrix);
    void *get_transform;
    HRESULT(WINAPI *set_viewport)(DEV *self, void *viewport);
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
    void *set_texture;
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
#define D3DCLEAR_ZBUFFER 0x2
#define D3DPT_TRIANGLELIST 4
#define D3DFVF_XYZ 0x002
#define D3DFVF_DIFFUSE 0x040
#define D3DFVF_XYZDIFFUSE (D3DFVF_XYZ | D3DFVF_DIFFUSE)

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

#define F10 0x3f800000ul
#define F00 0x00000000ul
#define F02 0x3e4ccccdul
#define F05 0x3f000000ul
#define F08 0x3f4ccccdul

typedef struct {
    DWORD x;
    DWORD y;
    DWORD z;
    DWORD color;
} XV;

static XV vert(DWORD x, DWORD y, DWORD z, DWORD color) {
    XV v;
    v.x = x;
    v.y = y;
    v.z = z;
    v.color = color;
    return v;
}

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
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

static void zline(const char *tag, DWORD value) {
    put(tag);
    put("=");
    put_hex(value);
    put("\r\n");
}

/* 重なる三角形 2 枚 — 全面を覆う形で z が違う。first の 3 頂点を先に描く */
static void overlap_case(DEV *dev, SURFACE *rt, const char *tag, DWORD z1, DWORD c1, DWORD z2, DWORD c2) {
    D3DRECT all = {0, 0, 8, 8};
    XV verts[6];
    verts[0] = vert(0xbf800000ul, F10, z1, c1);
    verts[1] = vert(0x40400000ul, F10, z1, c1);
    verts[2] = vert(0xbf800000ul, 0xc0400000ul, z1, c1);
    verts[3] = vert(0xbf800000ul, F10, z2, c2);
    verts[4] = vert(0x40400000ul, F10, z2, c2);
    verts[5] = vert(0xbf800000ul, 0xc0400000ul, z2, c2);
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0, F10, 0);
    dev->vtbl->begin_scene(dev);
    dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_XYZDIFFUSE, verts, 6, 0);
    dev->vtbl->end_scene(dev);
    put(tag);
    put("-px");
    put_hex(peek(rt, 3, 3));
    put("\r\n");
}

/* 列挙の形式を保持する場所 */
static DWORD zformats[8 * 8];
static DWORD zcount;

/* 深度形式の列挙コールバック — 8 個の DWORD を写す */
static HRESULT WINAPI zfmt_cb(DWORD *format, void *ctx) {
    DWORD i;
    DWORD *out = zformats + zcount * 8;
    for (i = 0; i < 8; i = i + 1) out[i] = format[i];
    zcount = zcount + 1;
    (void)ctx;
    return 0;
}

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    SURFACE *zbuf;
    DEV *dev;
    DDSURFACEDESC2 desc;
    HRESULT hr;
    D3DRECT all = {0, 0, 8, 8};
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
    /* 深度の形式を列挙 */
    {
        HRESULT(WINAPI * ezbf)(D7 *self, const GUID *guid, void *cb, void *ctx);
        DWORD *vt7 = (DWORD *)d7->vtbl;
        DWORD i;
        zcount = 0;
        ezbf = (void *)vt7[6];
        hr = ezbf(d7, &GUID_RGB, (void *)zfmt_cb, NULL);
        zline("zenum", (DWORD)hr);
        zline("zcount", zcount);
        for (i = 0; i < zcount && i < 4; i = i + 1) {
            put("zfmt");
            put_hex(i);
            put("-fl");
            put_hex(zformats[i * 8 + 1]);
            put("-bc");
            put_hex(zformats[i * 8 + 3]);
            put("-zm");
            put_hex(zformats[i * 8 + 4]);
            put("-sd");
            put_hex(zformats[i * 8 + 5]);
            put("-sm");
            put_hex(zformats[i * 8 + 6]);
            put("\r\n");
        }
    }
    rt = NULL;
    hr = dd7->vtbl->create_surface(dd7, &desc, &rt, NULL);
    zline("rt", (DWORD)hr);
    /* 深度面 — 16 ビットの ZBUFFER 形式 */
    zero_bytes(&desc, sizeof desc);
    desc.size = sizeof desc;
    desc.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    desc.width = 8;
    desc.height = 8;
    /* 列挙された形式をそのまま写す — 8 個の DWORD */
    {
        DWORD *pf = (DWORD *)&desc.format;
        DWORD i;
        for (i = 0; i < 8; i = i + 1) pf[i] = zformats[i];
    }
    desc.caps.caps = DDSCAPS_ZBUFFER | DDSCAPS_SYSTEMMEMORY;
    zbuf = NULL;
    hr = dd7->vtbl->create_surface(dd7, &desc, &zbuf, NULL);
    zline("zcreate", (DWORD)hr);
    if (zbuf == NULL) {
        /* システムメモリを外してみる */
        desc.caps.caps = DDSCAPS_ZBUFFER;
        hr = dd7->vtbl->create_surface(dd7, &desc, &zbuf, NULL);
        zline("zcreate-nosys", (DWORD)hr);
    }
    /* 貼り付け — AddAttachedSurface はスロット 3 */
    if (zbuf != NULL && rt != NULL) {
        HRESULT(WINAPI * attach)(SURFACE *self, SURFACE *attached);
        DWORD *vt = (DWORD *)rt->vtbl;
        attach = (void *)vt[3];
        hr = attach(rt, zbuf);
        zline("attach", (DWORD)hr);
    }
    dev = NULL;
    hr = d7->vtbl->create_device(d7, &GUID_RGB, rt, &dev);
    zline("dev", (DWORD)hr);
    /* 深度系のステートの既定値 */
    value = 0xaa;
    dev->vtbl->get_render_state(dev, 7, &value);
    zline("rs7", value);
    value = 0xaa;
    dev->vtbl->get_render_state(dev, 14, &value);
    zline("rs14", value);
    value = 0xaa;
    dev->vtbl->get_render_state(dev, 23, &value);
    zline("rs23", value);
    /* ライティングを消してカリングも消す */
    dev->vtbl->set_render_state(dev, 137, 0);
    dev->vtbl->set_render_state(dev, 22, 1);
    /* z のクリア — 面を貼る前は ZBUFFER_NOTPRESENT? */
    hr = dev->vtbl->clear(dev, 1, &all, D3DCLEAR_ZBUFFER, 0, F10, 0);
    zline("zclear", (DWORD)hr);
    /* 遠い赤 (z=0.8) を先に・近い緑 (z=0.2) を後に — 深度が効けば緑 */
    overlap_case(dev, rt, "z-farnear", F08, 0xffff0000ul, F02, 0xff00ff00ul);
    /* 近い緑を先に・遠い赤を後に — 深度が効けば緑のまま、効かなければ赤 */
    overlap_case(dev, rt, "z-nearfar", F02, 0xff00ff00ul, F08, 0xffff0000ul);
    /* z テストを切る — 近 far 逆順で赤が勝つはず (後勝ち) */
    dev->vtbl->set_render_state(dev, 7, 0);
    overlap_case(dev, rt, "zoff-nearfar", F02, 0xff00ff00ul, F08, 0xffff0000ul);
    dev->vtbl->set_render_state(dev, 7, 1);
    /* クリアの z を 0.1 に — z=0.2 の三角形は通らないはず */
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0, F02, 0);
    dev->vtbl->begin_scene(dev);
    dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_XYZDIFFUSE, NULL, 0, 0);
    dev->vtbl->end_scene(dev);
    {
        XV tri[3];
        tri[0] = vert(0xbf800000ul, F10, F02, 0xff00ff00ul);
        tri[1] = vert(0x40400000ul, F10, F02, 0xff00ff00ul);
        tri[2] = vert(0xbf800000ul, 0xc0400000ul, F02, 0xff00ff00ul);
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0, 0x3dcccccdul, 0);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_XYZDIFFUSE, tri, 3, 0);
        dev->vtbl->end_scene(dev);
        put("zclear01-px");
        put_hex(peek(rt, 3, 3));
        put("\r\n");
        /* クリア z を 0.5 に — 緑 (0.2) は通る */
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0, F05, 0);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_XYZDIFFUSE, tri, 3, 0);
        dev->vtbl->end_scene(dev);
        put("zclear05-px");
        put_hex(peek(rt, 3, 3));
        put("\r\n");
    }
    /* zwrite を切る (state 14 = 0) — 先に近い緑・後に遠い赤で、
       書き込まなければ赤はテストに勝てないが緑も残らない? */
    dev->vtbl->set_render_state(dev, 14, 0);
    overlap_case(dev, rt, "znowrite", F02, 0xff00ff00ul, F08, 0xffff0000ul);
    /* zfunc を変える — 23 を 6 (GREATER?) や 4 (LESSEQUAL?) に */
    dev->vtbl->set_render_state(dev, 14, 1);
    dev->vtbl->set_render_state(dev, 23, 6);
    overlap_case(dev, rt, "zfunc6", F02, 0xff00ff00ul, F08, 0xffff0000ul);
    dev->vtbl->set_render_state(dev, 23, 2);
    overlap_case(dev, rt, "zfunc2", F02, 0xff00ff00ul, F08, 0xffff0000ul);
    dev->vtbl->set_render_state(dev, 23, 4);
    overlap_case(dev, rt, "zfunc4", F02, 0xff00ff00ul, F08, 0xffff0000ul);
    /* 深度面を読む — クリアの z がどう格納されるか */
    if (zbuf != NULL) {
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_ZBUFFER, 0, F05, 0);
        put("zmem05-px");
        put_hex(peek(zbuf, 3, 3));
        put("\r\n");
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_ZBUFFER, 0, F10, 0);
        put("zmem10-px");
        put_hex(peek(zbuf, 3, 3));
        put("\r\n");
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_ZBUFFER, 0, F00, 0);
        put("zmem00-px");
        put_hex(peek(zbuf, 3, 3));
        put("\r\n");
    }
    ExitProcess(42);
    return 0;
}
