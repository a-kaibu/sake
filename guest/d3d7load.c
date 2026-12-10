/*
 * Direct3D 7 の残りの小さいスロット: Load・GetInfo・EvictManagedTextures・
 * 頂点バッファの QueryInterface の規則を測る。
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

static void tex_desc_caps(DDSURFACEDESC2 *d, DWORD width, DWORD height, DWORD caps) {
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
    d->caps.caps = caps;
}

static void tex_desc(DDSURFACEDESC2 *d, DWORD width, DWORD height) {
    tex_desc_caps(d, width, height, DDSCAPS_TEXTURE);
}

static void paint_src(SURFACE *tex) {
    DDSURFACEDESC2 d;
    zero_bytes(&d, sizeof d);
    d.size = sizeof d;
    if (tex->vtbl->lock(tex, NULL, &d, 0, NULL) != 0) return;
    {
        BYTE *r0 = (BYTE *)d.surface;
        BYTE *r1 = r0 + (DWORD)d.pitch;
        r0[0] = 0x00; r0[1] = 0xf8; r0[2] = 0xe0; r0[3] = 0x07;
        r1[0] = 0x1f; r1[1] = 0x00; r1[2] = 0xff; r1[3] = 0xff;
    }
    tex->vtbl->unlock(tex, NULL);
}

static void dump_tex(SURFACE *tex, const char *tag) {
    DDSURFACEDESC2 d;
    int x, y;
    zero_bytes(&d, sizeof d);
    d.size = sizeof d;
    if (tex->vtbl->lock(tex, NULL, &d, 0, NULL) != 0) return;
    for (y = 0; y < (int)d.height && y < 3; y++) {
        BYTE *row = (BYTE *)d.surface + (DWORD)y * (DWORD)d.pitch;
        put(tag); put(" ");
        for (x = 0; x < (int)d.width && x < 3; x++) {
            WORD px = (WORD)(row[x * 2] | ((DWORD)row[x * 2 + 1] << 8));
            if (px != 0) { put_hex((DWORD)x); put(":"); put_hex(px); put(" "); }
        }
        put("\r\n");
    }
    tex->vtbl->unlock(tex, NULL);
}

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    DEV *dev;
    VB *vb;
    SURFACE *tsrc;
    SURFACE *tdst;
    SURFACE *tsys;
    SURFACE *tbig;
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

    /* Load — 2x2 のテクスチャを全体コピー、部分コピー、行き先の点つきでコピー */
    tex_desc(&desc, 2, 2);
    tsrc = NULL;
    line("tsrc", (DWORD)dd7->vtbl->create_surface(dd7, &desc, &tsrc, NULL));
    tex_desc(&desc, 2, 2);
    tdst = NULL;
    line("tdst", (DWORD)dd7->vtbl->create_surface(dd7, &desc, &tdst, NULL));
    paint_src(tsrc);
    {
        DWORD pt[2];
        DWORD rc[4];
        pt[0] = 0; pt[1] = 0;
        rc[0] = 0; rc[1] = 0; rc[2] = 2; rc[3] = 2;
        line("load-full", (DWORD)dev->vtbl->load(dev, tdst, pt, tsrc, rc, 0));
    }
    dump_tex(tdst, "ldfull");
    {
        DWORD pt[2];
        DWORD rc[4];
        pt[0] = 1; pt[1] = 1;
        rc[0] = 0; rc[1] = 0; rc[2] = 1; rc[3] = 1;
        line("load-part", (DWORD)dev->vtbl->load(dev, tdst, pt, tsrc, rc, 0));
    }
    dump_tex(tdst, "ldpart");
    /* NULL の座標では全体を写す。大きさが違えば invalid、明示した矩形が外なら invalid */
    line("load-nullcoords", (DWORD)dev->vtbl->load(dev, tdst, NULL, tsrc, NULL, 0));
    dump_tex(tdst, "ldnull");
    tex_desc(&desc, 4, 4);
    tbig = NULL;
    line("tbig", (DWORD)dd7->vtbl->create_surface(dd7, &desc, &tbig, NULL));
    line("load-size-null", (DWORD)dev->vtbl->load(dev, tbig, NULL, tsrc, NULL, 0));
    {
        DWORD pt[2];
        DWORD rc[4];
        pt[0] = 1; pt[1] = 1;
        rc[0] = 0; rc[1] = 0; rc[2] = 2; rc[3] = 2;
        line("load-big-fit", (DWORD)dev->vtbl->load(dev, tbig, pt, tsrc, rc, 0));
    }
    {
        DWORD pt[2];
        DWORD rc[4];
        pt[0] = 2; pt[1] = 0;
        rc[0] = 0; rc[1] = 0; rc[2] = 1; rc[3] = 1;
        line("load-out", (DWORD)dev->vtbl->load(dev, tdst, pt, tsrc, rc, 0));
    }
    {
        DWORD pt[2];
        DWORD rc[4];
        pt[0] = 0; pt[1] = 0;
        rc[0] = 0; rc[1] = 0; rc[2] = 0; rc[3] = 0;
        line("load-empty", (DWORD)dev->vtbl->load(dev, tdst, pt, tsrc, rc, 0));
    }
    tex_desc_caps(&desc, 2, 2, DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY);
    tsys = NULL;
    line("tsys", (DWORD)dd7->vtbl->create_surface(dd7, &desc, &tsys, NULL));
    line("load-sysmem", (DWORD)dev->vtbl->load(dev, tsys, NULL, tsrc, NULL, 0));
    line("load-flag1ok", (DWORD)dev->vtbl->load(dev, tdst, NULL, tsrc, NULL, 1));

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
