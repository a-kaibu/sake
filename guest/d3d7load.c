/*
 * Direct3D 7 の残りの小さいスロット: Load・GetInfo・EvictManagedTextures・
 * 頂点バッファの QueryInterface の規則を測る。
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
typedef struct VBV VBV;
typedef struct VB VB;

struct D7V {
    UNKNOWN(D7);
    METHOD(enum_devices, D7 *self, void *cb, void *ctx);
    METHOD(create_device, D7 *self, const GUID *guid, SURFACE *surface, DEV **device);
    METHOD(create_vertex_buffer, D7 *self, void *desc, VB **vb, DWORD flags);
    void *enum_zbuffer_formats;
    HRESULT(WINAPI *evict_managed_textures)(D7 *self);
};

struct D7 {
    D7V *vtbl;
};

struct VBV {
    HRESULT(WINAPI *query_interface)(VB *self, const GUID *iid, void **out);
    void *add_ref;
    void *release;
    void *lock;
    void *unlock;
    void *process_vertices;
    void *get_desc;
    void *optimize;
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
    void *get_direct3d;
    void *set_render_target;
    void *get_render_target;
    void *clear;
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
    void *draw_primitive;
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
    void *validate_device;
    void *apply_state_block;
    void *capture_state_block;
    void *delete_state_block;
    void *create_state_block;
    HRESULT(WINAPI *load)(DEV *self, void *dst, void *point, void *src, void *rect, DWORD flags);
    void *light_enable;
    void *get_light_enable;
    void *set_clip_plane;
    void *get_clip_plane;
    HRESULT(WINAPI *get_info)(DEV *self, DWORD info_id, void *out, DWORD size);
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

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID IID_VB7 = {0xf5049e7d, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID IID_DEV7 = {0xf5049e79, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID IID_BOGUS = {0xdeadbeef, 0x1234, 0x5678, {0x9a, 0xbc, 0xde, 0xf0, 0x12, 0x34, 0x56, 0x78}};

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    DEV *dev;
    VB *vb;
    DDSURFACEDESC2 desc;
    VBDesc vbdesc;
    HRESULT hr;
    DWORD info[8];
    void *qiout;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("start", 0);
    m = LoadLibraryA("ddraw.dll");
    line("lib", m != NULL ? 1u : 0u);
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

    /* EvictManagedTextures — 管理テクスチャが無くても */
    line("evict", (DWORD)d7->vtbl->evict_managed_textures(d7));
    line("evict2", (DWORD)d7->vtbl->evict_managed_textures(d7));

    /* GetInfo — id と大きさの組み合わせ */
    for (i = 0; i < 8; i = i + 1) info[i] = 0xa5a5a5a5;
    line("info1", (DWORD)dev->vtbl->get_info(dev, 1, info, 32));
    put("info1=");
    for (i = 0; i < 8; i = i + 1) {
        put(" ");
        put_hex(info[i]);
    }
    put("\r\n");
    for (i = 0; i < 8; i = i + 1) info[i] = 0xa5a5a5a5;
    line("info0", (DWORD)dev->vtbl->get_info(dev, 0, info, 32));
    put("info0=");
    for (i = 0; i < 8; i = i + 1) {
        put(" ");
        put_hex(info[i]);
    }
    put("\r\n");
    line("info2", (DWORD)dev->vtbl->get_info(dev, 2, info, 32));
    line("info3", (DWORD)dev->vtbl->get_info(dev, 3, info, 32));
    line("info99", (DWORD)dev->vtbl->get_info(dev, 99, info, 32));
    line("info1s0", (DWORD)dev->vtbl->get_info(dev, 1, info, 0));
    line("info1s4", (DWORD)dev->vtbl->get_info(dev, 1, info, 4));
    line("info1s16", (DWORD)dev->vtbl->get_info(dev, 1, info, 16));

    /* Load — NULL の組み合わせ */

    /* 頂点バッファの QueryInterface */
    zero_bytes(&vbdesc, sizeof vbdesc);
    vbdesc.size = sizeof vbdesc;
    vbdesc.caps = 0;
    vbdesc.fvf = 0x1c4;
    vbdesc.numverts = 3;
    vb = NULL;
    line("mark-vb", 2);
    line("vb-create", (DWORD)d7->vtbl->create_vertex_buffer(d7, &vbdesc, &vb, 0));
    qiout = NULL;
    line("vbqi-self", (DWORD)vb->vtbl->query_interface(vb, &IID_VB7, &qiout));
    put("vbqi-same=");
    put_hex(qiout == (void *)vb ? 1u : 0u);
    put("\r\n");
    qiout = NULL;
    line("vbqi-dev", (DWORD)vb->vtbl->query_interface(vb, &IID_DEV7, &qiout));
    qiout = NULL;
    line("vbqi-bogus", (DWORD)vb->vtbl->query_interface(vb, &IID_BOGUS, &qiout));
    (void)rt;
    ExitProcess(42);
    return 42;
}
