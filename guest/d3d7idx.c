/*
 * Direct3D 7 の索引のある描画 (D3D2): DrawIndexedPrimitive の検査と索引の辿り方を測る。
 * 同じ三角形を索引の順で描き分け、範囲外の索引・頂点数との関係・先頭の添え字を確かめる。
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

/* DrawIndexedPrimitive (26) まで位置合わせ。 */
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
    HRESULT(WINAPI *draw_indexed_primitive)(DEV *self, DWORD primtype, DWORD fvf, void *vertices, DWORD count, WORD *indices, DWORD index_count, DWORD flags);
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
#define D3DPT_TRIANGLESTRIP 5
#define D3DFVF_TLVERTEX 0x1c4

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

static void dump(SURFACE *surface, const char *tag) {
    DDSURFACEDESC2 d;
    HRESULT hr;
    int x, y;
    zero_bytes(&d, sizeof d);
    d.size = sizeof d;
    hr = surface->vtbl->lock(surface, NULL, &d, 0, NULL);
    if (hr != 0) {
        put(tag);
        put("-lock=");
        put_hex((DWORD)hr);
        put("\r\n");
        return;
    }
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

static void draw_indexed(DEV *dev, SURFACE *rt, const char *tag, TLV *verts, DWORD vcount, WORD *indices, DWORD icount, DWORD primtype) {
    HRESULT hr;
    D3DRECT all = {0, 0, 8, 8};
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    dev->vtbl->begin_scene(dev);
    hr = dev->vtbl->draw_indexed_primitive(dev, primtype, D3DFVF_TLVERTEX, verts, vcount, indices, icount, 0);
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
    DDSURFACEDESC2 desc;
    HRESULT hr;
    TLV v[4];
    WORD idx[8];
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
    /* 頂点: 0 は左上、1 は右上、2 は左下、3 は右下 (画面内)。色は白 */
    v[0] = vert(F05, F05, 0xffffffff);
    v[1] = vert(F70, F05, 0xffffffff);
    v[2] = vert(F05, F70, 0xffffffff);
    v[3] = vert(F70, F70, 0xffffffff);
    /* 三角形 0-1-2 (反時計回り — 灯るはず) */
    idx[0] = 0; idx[1] = 1; idx[2] = 2;
    draw_indexed(dev, rt, "list012", v, 4, idx, 3, D3DPT_TRIANGLELIST);
    /* 逆順 2-1-0 (時計回り — 灯らないはず) */
    idx[0] = 2; idx[1] = 1; idx[2] = 0;
    draw_indexed(dev, rt, "list210", v, 4, idx, 3, D3DPT_TRIANGLELIST);
    /* 索引の数 0 */
    draw_indexed(dev, rt, "count0", v, 4, idx, 0, D3DPT_TRIANGLELIST);
    /* 索引の数 4 (3 の倍数でない) */
    idx[0] = 0; idx[1] = 1; idx[2] = 2; idx[3] = 0;
    draw_indexed(dev, rt, "count4", v, 4, idx, 4, D3DPT_TRIANGLELIST);
    /* ストリップ 0-1-2-3 — 三角形二つで四角になるはず */
    idx[0] = 0; idx[1] = 1; idx[2] = 2; idx[3] = 3;
    draw_indexed(dev, rt, "strip", v, 4, idx, 4, D3DPT_TRIANGLESTRIP);
    /* 二つの三角形をひとつのリストで: 0-1-2 と 1-3-2 */
    idx[0] = 0; idx[1] = 1; idx[2] = 2;
    idx[3] = 1; idx[4] = 3; idx[5] = 2;
    draw_indexed(dev, rt, "two", v, 4, idx, 6, D3DPT_TRIANGLELIST);
    /* 未知の種類 99 */
    idx[0] = 0; idx[1] = 1; idx[2] = 2;
    dev->vtbl->begin_scene(dev);
    hr = dev->vtbl->draw_indexed_primitive(dev, 99, D3DFVF_TLVERTEX, v, 4, idx, 3, 0);
    dev->vtbl->end_scene(dev);
    line("badtype", (DWORD)hr);
    ExitProcess(42);
    return 0;
}
