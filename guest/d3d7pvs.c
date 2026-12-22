/*
 * Direct3D 7 の ProcessVerticesStrided: ユーザーのメモリの頂点を変換する規則を測る。
 * 第5引数は源の FVF — どの配列を読むかを示す。行き先は XYZRHW 系のバッファで、
 * 書かれたビットを読んで ProcessVertices (d3d7pv) と較べる。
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
    void *get_desc;
    void *optimize;
    HRESULT(WINAPI *process_vertices_strided)(VB *self, DWORD op, DWORD dst_idx, DWORD count, void *data, DWORD fvf, DEV *device, DWORD flags);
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

#define D3DFVF_XYZ 0x2
#define D3DFVF_XYZDIFFUSE 0x42
#define D3DFVF_XYZRHWDIFFUSE 0x44
#define D3DVOP_TRANSFORM 1u
#define D3DPV_DONOTCOPYDATA 1u

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

#define F10 0x3f800000ul
#define F05 0x3f000000ul
#define F20 0x40000000ul

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

/* 行き先のバッファの頂点を n 個の DWORD で出す */
static void dump_dst(VB *vb, const char *tag, DWORD at, DWORD dwords, DWORD stride_dwords) {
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
    v = (DWORD *)data + at * stride_dwords;
    put(tag);
    for (i = 0; i < dwords; i = i + 1) {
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

/* D3DDRAWPRIMITIVESTRIDEDDATA — position・normal・diffuse・specular・texture[8] の
   {指し先, ストライド} の対。全部で 12 対 96 バイト */
struct strided {
    DWORD pos[2];
    DWORD normal[2];
    DWORD diffuse[2];
    DWORD specular[2];
    DWORD tex[8][2];
};

void entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    DEV *dev;
    VB *dst;
    DDSURFACEDESC2 desc;
    HRESULT hr;
    void *data;
    DWORD size;
    DWORD *v;
    DWORD mat[16];
    DWORD vp[6];
    DWORD i;
    /* ストライドつきの源 — 位置は 16 バイトごと (4 バイトの詰め物つき)、色は 8 バイトごと */
    DWORD pos[4 * 4];
    DWORD col[4 * 2];
    DWORD texuv[4 * 3];
    struct strided sd;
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
    zero_bytes(vp, sizeof vp);
    vp[0] = 0;
    vp[1] = 0;
    vp[2] = 8;
    vp[3] = 4;
    vp[4] = 0;
    vp[5] = F10;
    line("setvp", (DWORD)dev->vtbl->set_viewport(dev, vp));
    zero_bytes(mat, sizeof mat);
    mat[0] = F10;
    mat[5] = F10;
    mat[10] = F10;
    mat[15] = F10;
    line("st1", (DWORD)dev->vtbl->set_transform(dev, 1, mat));
    line("st2", (DWORD)dev->vtbl->set_transform(dev, 2, mat));
    line("st3", (DWORD)dev->vtbl->set_transform(dev, 3, mat));
    /* 源の配列 — pv と同じ位置と色。詰め物は 0xdead のビット */
    for (i = 0; i < 16; i = i + 1) pos[i] = 0xdeaddead;
    pos[0] = F10;
    pos[1] = F10;
    pos[2] = F05;
    pos[4] = F20;
    pos[5] = F10;
    pos[6] = F05;
    pos[8] = F10;
    pos[9] = F20;
    pos[10] = F05;
    pos[12] = F05;
    pos[13] = 0x3fc00000;
    pos[14] = F05;
    for (i = 0; i < 8; i = i + 1) col[i] = 0xdeaddead;
    col[0] = 0x00ff0000;
    col[2] = 0x0000ff00;
    col[4] = 0x000000ff;
    col[6] = 0x00ffffff;
    for (i = 0; i < 12; i = i + 1) texuv[i] = 0xdeaddead;
    texuv[0] = F05;
    texuv[1] = F10;
    texuv[3] = F10;
    texuv[4] = F05;
    zero_bytes(&sd, sizeof sd);
    sd.pos[0] = (DWORD)(void *)pos;
    sd.pos[1] = 16;
    sd.diffuse[0] = (DWORD)(void *)col;
    sd.diffuse[1] = 8;
    sd.tex[0][0] = (DWORD)(void *)texuv;
    sd.tex[0][1] = 12;
    /* 行き先 — XYZRHW|DIFFUSE */
    dst = make_vb(d7, D3DFVF_XYZRHWDIFFUSE, 4);
    if (dst == NULL) {
        line("makevb", 0xdead);
        ExitProcess(1);
    }
    data = NULL;
    hr = dst->vtbl->lock(dst, 0, &data, &size);
    line("lockdst", (DWORD)hr);
    v = (DWORD *)data;
    for (i = 0; i < 4 * 5; i = i + 1) v[i] = 0xa5a5a5a5;
    dst->vtbl->unlock(dst);
    /* 基本 — TRANSFORM で 4 個。pv の dst0-3 と同じビットのはず */
    line("pvs-tr", (DWORD)dst->vtbl->process_vertices_strided(dst, D3DVOP_TRANSFORM, 0, 4, &sd, D3DFVF_XYZDIFFUSE, dev, 0));
    dump_dst(dst, "dst0", 0, 5, 5);
    dump_dst(dst, "dst1", 1, 5, 5);
    dump_dst(dst, "dst2", 2, 5, 5);
    dump_dst(dst, "dst3", 3, 5, 5);
    /* op=0 — 変換なし */
    data = NULL;
    dst->vtbl->lock(dst, 0, &data, &size);
    v = (DWORD *)data;
    for (i = 0; i < 4 * 5; i = i + 1) v[i] = 0xa5a5a5a5;
    dst->vtbl->unlock(dst);
    line("pvs-op0", (DWORD)dst->vtbl->process_vertices_strided(dst, 0, 0, 3, &sd, D3DFVF_XYZDIFFUSE, dev, 0));
    dump_dst(dst, "op0-0", 0, 5, 5);
    /* 源の FVF が零 — 何を読むか */
    line("pvs-fvf0", (DWORD)dst->vtbl->process_vertices_strided(dst, D3DVOP_TRANSFORM, 0, 2, &sd, 0, dev, 0));
    dump_dst(dst, "fvf0-0", 0, 5, 5);
    /* 源の FVF は位置だけ — 色はどうなる */
    line("pvs-xyz", (DWORD)dst->vtbl->process_vertices_strided(dst, D3DVOP_TRANSFORM, 0, 2, &sd, D3DFVF_XYZ, dev, 0));
    dump_dst(dst, "xyz-0", 0, 5, 5);
    /* 行き先のずらし */
    line("pvs-idx", (DWORD)dst->vtbl->process_vertices_strided(dst, D3DVOP_TRANSFORM, 1, 1, &sd, D3DFVF_XYZDIFFUSE, dev, 0));
    dump_dst(dst, "idx1", 1, 5, 5);
    /* DONOTCOPYDATA */
    data = NULL;
    dst->vtbl->lock(dst, 0, &data, &size);
    v = (DWORD *)data;
    for (i = 0; i < 4 * 5; i = i + 1) v[i] = 0xa5a5a5a5;
    dst->vtbl->unlock(dst);
    line("pvs-dnc", (DWORD)dst->vtbl->process_vertices_strided(dst, D3DVOP_TRANSFORM, 0, 3, &sd, D3DFVF_XYZDIFFUSE, dev, D3DPV_DONOTCOPYDATA));
    dump_dst(dst, "dnc0", 0, 5, 5);
    /* count 0 */
    line("pvs-zero", (DWORD)dst->vtbl->process_vertices_strided(dst, D3DVOP_TRANSFORM, 0, 0, &sd, D3DFVF_XYZDIFFUSE, dev, 0));
    /* テクスチャの座標つき — 行き先は XYZRHW|DIFFUSE|TEX1、源も TEX1 */
    {
        VB *tdst = make_vb(d7, 0x144, 4);
        DWORD tfvf = 0x42 | 0x100;
        line("pvs-tex", (DWORD)tdst->vtbl->process_vertices_strided(tdst, D3DVOP_TRANSFORM, 0, 2, &sd, tfvf, dev, 0));
        dump_dst(tdst, "tex0", 0, 7, 7);
    }
    /* NULL のデータ構造・NULL の位置は実機でクラッシュする (測定済み — プローブには残せない) */
    (void)rt;
    ExitProcess(42);
    ExitProcess(42);
}
