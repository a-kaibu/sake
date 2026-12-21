/*
 * Direct3D 7 の小さいスロット群: Optimize・ValidateDevice・GetDirect3D・
 * QueryInterface・PreLoad・ComputeSphereVisibility のエラーと振る舞いを測る。
 *
 * 出力には実行のたびに変わる値 (アドレス) を含めない — 同じか違うかだけ出す。
 */
#include "out.h"
#include "ddraw.h"

#define DDSCAPS_3DDEVICE 0x2000u

typedef void *HMODULE;
IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE mod, const char *name);
IMPORT void WINAPI ExitProcess(UINT code);

typedef struct D7V D7V;
typedef struct D7 D7;
typedef struct DEVV DEVV;
typedef struct DEV DEV;
typedef struct VBV VBV;
typedef struct VB VB;

struct D7V {
    UNKNOWN(D7);
    METHOD(enum_devices, D7 *self, void *cb, void *ctx);
    METHOD(create_device, D7 *self, const GUID *guid, SURFACE *surface, DEV **device);
    HRESULT(WINAPI *create_vertex_buffer)(D7 *self, void *desc, VB **vb, DWORD unused);
    void *enum_zbuffer_formats;
    void *evict_managed_textures;
};

struct D7 {
    D7V *vtbl;
};

struct VBV {
    UNKNOWN(VB);
    HRESULT(WINAPI *lock)(VB *self, DWORD flags, void **data, DWORD *size);
    HRESULT(WINAPI *unlock)(VB *self);
    void *process_vertices;
    HRESULT(WINAPI *get_desc)(VB *self, void *desc);
    HRESULT(WINAPI *optimize)(VB *self, DEV *device, DWORD flags);
    void *process_vertices_strided;
};

struct VB {
    VBV *vtbl;
};

struct DEVV {
    UNKNOWN(DEV);
    void *get_caps;
    void *enum_texture_formats;
    HRESULT(WINAPI *begin_scene)(DEV *self);
    HRESULT(WINAPI *end_scene)(DEV *self);
    HRESULT(WINAPI *get_direct3d)(DEV *self, D7 **out);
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
    HRESULT(WINAPI *begin_state_block)(DEV *self);
    HRESULT(WINAPI *end_state_block)(DEV *self, DWORD *out);
    HRESULT(WINAPI *pre_load)(DEV *self, void *object);
    void *draw_primitive;
    void *draw_indexed_primitive;
    void *set_clip_status;
    void *get_clip_status;
    void *draw_primitive_strided;
    void *draw_indexed_primitive_strided;
    void *draw_primitive_vb;
    void *draw_indexed_primitive_vb;
    HRESULT(WINAPI *compute_sphere_visibility)(DEV *self, void *centers, void *radii, DWORD count, DWORD flags, DWORD *out);
    void *get_texture;
    void *set_texture;
    void *get_texture_stage_state;
    void *set_texture_stage_state;
    HRESULT(WINAPI *validate_device)(DEV *self, DWORD *passes);
    void *apply_state_block;
    void *capture_state_block;
    void *delete_state_block;
    void *create_state_block;
    void *load;
    void *light_enable;
    void *get_light_enable;
    void *set_clip_plane;
    void *get_clip_plane;
};

struct DEV {
    DEVV *vtbl;
};

typedef struct {
    DWORD size;
    DWORD caps;
    DWORD fvf;
    DWORD numverts;
} VBDesc;

#define D3DFVF_TLVERTEX 0x1c4

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID IID_D3DDEV7 = {0xf5049e79, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    D7 *got;
    SURFACE *rt;
    DEV *dev;
    VB *vb;
    VBDesc vd;
    DDSURFACEDESC2 desc;
    HRESULT hr;
    DWORD passes;
    void *unknown;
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
    desc.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    desc.width = 8;
    desc.height = 4;
    desc.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE;
    rt = NULL;
    hr = dd7->vtbl->create_surface(dd7, &desc, &rt, NULL);
    line("surface", (DWORD)hr);
    dev = NULL;
    hr = d7->vtbl->create_device(d7, &GUID_RGB, rt, &dev);
    line("dev", (DWORD)hr);
    /* ValidateDevice — テクスチャ無しの既定の状態で */
    passes = 0xaa;
    hr = dev->vtbl->validate_device(dev, &passes);
    line("vd", (DWORD)hr);
    line("vd-passes", passes);
    /* GetDirect3D — 作ったオブジェクトと同じか */
    got = NULL;
    hr = dev->vtbl->get_direct3d(dev, &got);
    line("gd3d", (DWORD)hr);
    line("gd3d-same", got == d7 ? 1 : 0);
    {
        /* 返されたオブジェクトは参照が一つ増えている: 一度手放した後の数は、増やして減らした後の数より一つ少ない。 */
        DWORD(WINAPI **slot)(void *) = *(DWORD(WINAPI ***)(void *))got;
        DWORD held;
        slot[1](got);
        held = slot[2](got);
        line("gd3d-lent", held - slot[2](got));
    }
    /* QueryInterface — 装置の IID で */
    unknown = NULL;
    hr = dev->vtbl->query_interface(dev, &IID_D3DDEV7, &unknown);
    line("qidev", (DWORD)hr);
    line("qidev-same", unknown == (void *)dev ? 1 : 0);
    /* 未知の IID は */
    zero_bytes(&vd, sizeof vd);
    unknown = NULL;
    hr = dev->vtbl->query_interface(dev, (const GUID *)&vd, &unknown);
    line("qiunk", (DWORD)hr);
    /* 頂点バッファの Optimize */
    zero_bytes(&vd, sizeof vd);
    vd.size = sizeof vd;
    vd.fvf = D3DFVF_TLVERTEX;
    vd.numverts = 4;
    vb = NULL;
    hr = d7->vtbl->create_vertex_buffer(d7, &vd, &vb, 0);
    line("makevb", (DWORD)hr);
    line("opt", (DWORD)vb->vtbl->optimize(vb, dev, 0));
    line("opt-null", (DWORD)vb->vtbl->optimize(vb, NULL, 0));
    line("opt-flags", (DWORD)vb->vtbl->optimize(vb, dev, 1));
    /* PreLoad — NULL と頂点バッファで */
    line("preload-null", (DWORD)dev->vtbl->pre_load(dev, NULL));
    line("preload-vb", (DWORD)dev->vtbl->pre_load(dev, vb));
    ExitProcess(42);
    return 42;
}
