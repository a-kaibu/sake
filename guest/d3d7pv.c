/*
 * Direct3D 7 の ProcessVertices: 変換の演算・コピーの規則・エラーを測る。
 * 源の XYZ 頂点を変換して行き先の XYZRHW 頂点に書くか、行列を掛けた結果の
 * ビットを行き先のバッファから読んで確かめる。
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
    HRESULT(WINAPI *process_vertices)(VB *self, DWORD op, DWORD dst_idx, DWORD count, VB *src, DWORD src_idx, DEV *device, DWORD flags);
    HRESULT(WINAPI *get_desc)(VB *self, void *desc);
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
    HRESULT(WINAPI *clear)(DEV *self, DWORD count, void *rects, DWORD flags, DWORD color, DWORD z, DWORD stencil);
    HRESULT(WINAPI *set_transform)(DEV *self, DWORD kind, void *matrix);
    void *get_transform;
    HRESULT(WINAPI *set_viewport)(DEV *self, void *viewport);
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
    void *draw_primitive;
    void *draw_indexed_primitive;
    void *set_clip_status;
    void *get_clip_status;
    void *draw_primitive_strided;
    void *draw_indexed_primitive_strided;
    void *draw_primitive_vb;
    void *draw_indexed_primitive_vb;
    void *compute_sphere_visibility;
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

#define D3DCLEAR_TARGET 0x1
#define D3DPT_TRIANGLELIST 4
#define D3DFVF_TLVERTEX 0x1c4
#define D3DFVF_XYZDIFFUSE 0x42
#define D3DFVF_XYZRHWDIFFUSE 0x44
#define D3DVOP_LIGHT (1u << 10)
#define D3DVOP_TRANSFORM 1u
#define D3DVOP_CLIP 4u
#define D3DVOP_EXTENTS 8u
#define D3DPV_DONOTCOPYDATA 1u

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

#define F10 0x3f800000ul
#define F05 0x3f000000ul
#define F20 0x40000000ul
#define F30 0x40400000ul

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

/* 行き先のバッファの最初の頂点 (XYZRHW|DIFFUSE — 5 個の DWORD) を出す */
static void dump_dst(VB *vb, const char *tag, DWORD at) {
    void *data;
    DWORD size;
    DWORD *v;
    DWORD i;
    HRESULT hr;
    data = NULL;
    size = 0;
    hr = vb->vtbl->lock(vb, 0, &data, &size);
    if (hr != 0) {
        put(tag);
        put("=lockfail\r\n");
        return;
    }
    v = (DWORD *)data + at * 5;
    put(tag);
    for (i = 0; i < 5; i = i + 1) {
        put(" ");
        put_hex(v[i]);
    }
    put("\r\n");
    vb->vtbl->unlock(vb);
}

static VB *make_vb(D7 *d7, DWORD fvf, DWORD count) {
    VBDesc vd;
    VB *vb;
    zero_bytes(&vd, sizeof vd);
    vd.size = sizeof vd;
    vd.caps = 0;
    vd.fvf = fvf;
    vd.numverts = count;
    vb = NULL;
    if (d7->vtbl->create_vertex_buffer(d7, &vd, &vb, 0) != 0) return NULL;
    return vb;
}

void entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    DEV *dev;
    VB *src;
    VB *dst;
    DDSURFACEDESC2 desc;
    HRESULT hr;
    void *data;
    DWORD size;
    DWORD *v;
    DWORD mat[16];
    DWORD vp[6];
    DWORD i;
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
    /* ビューポート — 幅 8・高さ 4 (整数) */
    zero_bytes(vp, sizeof vp);
    vp[0] = 0;
    vp[1] = 0;
    vp[2] = 8;
    vp[3] = 4;
    vp[4] = 0;
    vp[5] = F10;
    line("setvp", (DWORD)dev->vtbl->set_viewport(dev, vp));
    /* 単位行列を world(1)・view(2)・projection(3) に */
    zero_bytes(mat, sizeof mat);
    mat[0] = F10;
    mat[5] = F10;
    mat[10] = F10;
    mat[15] = F10;
    line("st1", (DWORD)dev->vtbl->set_transform(dev, 1, mat));
    line("st2", (DWORD)dev->vtbl->set_transform(dev, 2, mat));
    line("st3", (DWORD)dev->vtbl->set_transform(dev, 3, mat));
    /* 源: XYZ|DIFFUSE の頂点 3 個 — (1,1,0.5)・(2,1,0.5)・(1,2,0.5) */
    src = make_vb(d7, D3DFVF_XYZDIFFUSE, 4);
    dst = make_vb(d7, D3DFVF_XYZRHWDIFFUSE, 4);
    if (src == NULL || dst == NULL) {
        line("makevb", 0xdead);
        ExitProcess(1);
    }
    data = NULL;
    hr = src->vtbl->lock(src, 0, &data, &size);
    line("locksrc", (DWORD)hr);
    v = (DWORD *)data;
    /* 頂点 0: (1,1,0.5) 赤 */
    v[0] = F10;
    v[1] = F10;
    v[2] = F05;
    v[3] = 0x00ff0000;
    /* 頂点 1: (2,1,0.5) 緑 */
    v[4] = F20;
    v[5] = F10;
    v[6] = F05;
    v[7] = 0x0000ff00;
    /* 頂点 2: (1,2,0.5) 青 */
    v[8] = F10;
    v[9] = F20;
    v[10] = F05;
    v[11] = 0x000000ff;
    /* 頂点 3: (0.5,1.5,0.5) 白 — 端数の座標でバイアスの式を確かめる */
    v[12] = F05;
    v[13] = 0x3fc00000;
    v[14] = F05;
    v[15] = 0x00ffffff;
    src->vtbl->unlock(src);
    /* 行き先を既知の値で埋める — 書かれなかった場所が分かるように */
    data = NULL;
    hr = dst->vtbl->lock(dst, 0, &data, &size);
    line("lockdst", (DWORD)hr);
    v = (DWORD *)data;
    for (i = 0; i < 4 * 5; i = i + 1) v[i] = 0xa5a5a5a5;
    dst->vtbl->unlock(dst);
    /* op=TRANSFORM で 3 個を 0 から 0 へ */
    line("pv-tr", (DWORD)dst->vtbl->process_vertices(dst, D3DVOP_TRANSFORM, 0, 4, src, 0, dev, 0));
    dump_dst(dst, "dst0", 0);
    dump_dst(dst, "dst1", 1);
    dump_dst(dst, "dst2", 2);
    dump_dst(dst, "dst3", 3);
    /* op=0 — 変換なし */
    data = NULL;
    dst->vtbl->lock(dst, 0, &data, &size);
    v = (DWORD *)data;
    for (i = 0; i < 4 * 5; i = i + 1) v[i] = 0xa5a5a5a5;
    dst->vtbl->unlock(dst);
    line("pv-op0", (DWORD)dst->vtbl->process_vertices(dst, 0, 0, 3, src, 0, dev, 0));
    dump_dst(dst, "op0-0", 0);
    /* CLIP・EXTENTS も足す */
    line("pv-all", (DWORD)dst->vtbl->process_vertices(dst, D3DVOP_TRANSFORM | D3DVOP_CLIP | D3DVOP_EXTENTS, 0, 3, src, 0, dev, 0));
    dump_dst(dst, "all0", 0);
    /* 未知の演算ビット */
    line("pv-unk", (DWORD)dst->vtbl->process_vertices(dst, 0x8000, 0, 3, src, 0, dev, 0));
    /* DONOTCOPYDATA — 行き先を既知の値に戻して、色を残すか確かめる */
    data = NULL;
    dst->vtbl->lock(dst, 0, &data, &size);
    v = (DWORD *)data;
    for (i = 0; i < 4 * 5; i = i + 1) v[i] = 0xa5a5a5a5;
    dst->vtbl->unlock(dst);
    line("pv-dnc", (DWORD)dst->vtbl->process_vertices(dst, D3DVOP_TRANSFORM, 0, 3, src, 0, dev, D3DPV_DONOTCOPYDATA));
    dump_dst(dst, "dnc0", 0);
    /* 行き先のずらし — dst_idx 1 に 1 個 */
    line("pv-idx", (DWORD)dst->vtbl->process_vertices(dst, D3DVOP_TRANSFORM, 1, 1, src, 1, dev, 0));
    dump_dst(dst, "idx1", 1);
    /* 範囲の外れ */
    line("pv-over", (DWORD)dst->vtbl->process_vertices(dst, D3DVOP_TRANSFORM, 2, 3, src, 0, dev, 0));
    line("pv-srcover", (DWORD)dst->vtbl->process_vertices(dst, D3DVOP_TRANSFORM, 0, 3, src, 2, dev, 0));
    /* 源と行き先が同じ */
    line("pv-same", (DWORD)src->vtbl->process_vertices(src, D3DVOP_TRANSFORM, 0, 1, src, 0, dev, 0));
    /* count 0 */
    line("pv-zero", (DWORD)dst->vtbl->process_vertices(dst, D3DVOP_TRANSFORM, 0, 0, src, 0, dev, 0));
    /* FVF の合わない行き先 — XYZ の行き先 */
    {
        VB *xdst = make_vb(d7, D3DFVF_XYZDIFFUSE, 4);
        line("pv-xyzdst", (DWORD)xdst->vtbl->process_vertices(xdst, D3DVOP_TRANSFORM, 0, 3, src, 0, dev, 0));
    }
    (void)rt;
    ExitProcess(42);
    ExitProcess(42);
}
