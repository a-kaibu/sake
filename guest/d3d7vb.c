/*
 * Direct3D 7 の頂点バッファ (D3D2): CreateVertexBuffer の検査、Lock・Unlock、
 * DrawPrimitiveVB の描画を測る。頂点をバッファに書いて三角形を灯し、
 * 描画が DrawPrimitive と同じ規則か確かめる。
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

/* Lock (3)・Unlock (4)・GetVertexBufferDesc (5)・Optimize (6)・ProcessVertices (7) */
struct VBV {
    UNKNOWN(VB);
    HRESULT(WINAPI *lock)(VB *self, DWORD flags, void **data, DWORD *size);
    HRESULT(WINAPI *unlock)(VB *self);
    void *process_vertices;
    HRESULT(WINAPI *get_desc)(VB *self, void *desc);
    HRESULT(WINAPI *optimize)(VB *self, void *device, DWORD flags);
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
    void *draw_primitive;
    void *draw_indexed_primitive;
    void *set_clip_status;
    void *get_clip_status;
    void *draw_primitive_strided;
    void *draw_indexed_primitive_strided;
    HRESULT(WINAPI *draw_primitive_vb)(DEV *self, DWORD primtype, VB *vb, DWORD start, DWORD count, DWORD flags);
    HRESULT(WINAPI *draw_indexed_primitive_vb)(DEV *self, DWORD primtype, VB *vb, DWORD start, DWORD count, WORD *indices, DWORD icount, DWORD flags);
    void *compute_sphere_visibility;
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

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

#define F10 0x3f800000ul
#define F05 0x3f000000ul
#define F70 0x40e00000ul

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

typedef struct {
    DWORD x;
    DWORD y;
    DWORD z;
    DWORD color;
} XV;

static XV xvert(DWORD x, DWORD y, DWORD z, DWORD color) {
    XV v;
    v.x = x;
    v.y = y;
    v.z = z;
    v.color = color;
    return v;
}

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

/* 面の中央 (2,2) の画素を読む */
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

void entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    DEV *dev;
    VB *vb;
    VBDesc vd;
    DDSURFACEDESC2 desc;
    HRESULT hr;
    void *data;
    DWORD size;
    TLV *verts;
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
    /* 頂点バッファの作成 — 検査の網羅 */
    zero_bytes(&vd, sizeof vd);
    vd.size = sizeof vd;
    vd.fvf = D3DFVF_TLVERTEX;
    vd.numverts = 8;
    vb = NULL;
    hr = d7->vtbl->create_vertex_buffer(d7, &vd, &vb, 0);
    line("cvb-ok", (DWORD)hr);
    line("cvb-nonnull", vb != NULL ? 1 : 0);
    line("vb-first", vb->vtbl->add_ref(vb));
    line("vb-before", vb->vtbl->release(vb));
    /* サイズの違う desc */
    zero_bytes(&vd, sizeof vd);
    vd.size = sizeof vd + 4;
    vd.fvf = D3DFVF_TLVERTEX;
    vd.numverts = 8;
    {
        VB *vb2 = NULL;
        hr = d7->vtbl->create_vertex_buffer(d7, &vd, &vb2, 0);
        line("cvb-bigsize", (DWORD)hr);
    }
    /* FVF 0 */
    zero_bytes(&vd, sizeof vd);
    vd.size = sizeof vd;
    vd.fvf = 0;
    vd.numverts = 8;
    {
        VB *vb2 = NULL;
        hr = d7->vtbl->create_vertex_buffer(d7, &vd, &vb2, 0);
        line("cvb-fvf0", (DWORD)hr);
    }
    /* 頂点の数 0 */
    zero_bytes(&vd, sizeof vd);
    vd.size = sizeof vd;
    vd.fvf = D3DFVF_TLVERTEX;
    vd.numverts = 0;
    {
        VB *vb2 = NULL;
        hr = d7->vtbl->create_vertex_buffer(d7, &vd, &vb2, 0);
        line("cvb-zero-verts", (DWORD)hr);
    }
    /* NULL の出力先 */
    zero_bytes(&vd, sizeof vd);
    vd.size = sizeof vd;
    vd.fvf = D3DFVF_TLVERTEX;
    vd.numverts = 8;
    if (vb == NULL) {
        line("no-vb", 1);
        ExitProcess(42);
        ExitProcess(0);
    }
    /* Lock — データと大きさ */
    data = NULL;
    size = 0;
    hr = vb->vtbl->lock(vb, 0, &data, &size);
    put("lock=");
    put_hex((DWORD)hr);
    put("-size");
    put_hex(size);
    put("-nonnull");
    put_hex(data != NULL ? 1 : 0);
    put("\r\n");
    if (data == NULL) {
        line("no-lock", 1);
        ExitProcess(42);
        ExitProcess(0);
    }
    /* 頂点を書く — 描いたら中央が灯る三角形 */
    verts = (TLV *)data;
    verts[0] = vert(F05, F05, 0xffff0000);
    verts[1] = vert(F70, F05, 0xffff0000);
    verts[2] = vert(F05, F70, 0xffff0000);
    /* もう一つ — 外れの三角形 (頂点 3 から) */
    verts[3] = vert(F70, F70, 0xff00ff00);
    verts[4] = vert(F70, F05, 0xff00ff00);
    verts[5] = vert(F05, F70, 0xff00ff00);
    hr = vb->vtbl->unlock(vb);
    line("unlock", (DWORD)hr);
    /* 描く — 開始 0 で 3 頂点 */
    {
        D3DRECT all = {0, 0, 8, 8};
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        hr = dev->vtbl->draw_primitive_vb(dev, D3DPT_TRIANGLELIST, vb, 0, 3, 0);
        dev->vtbl->end_scene(dev);
        line("drawvb", (DWORD)hr);
        line("vb-bound", vb->vtbl->add_ref(vb));
        line("vb-after", vb->vtbl->release(vb));
        put("drawvb-px=");
        put_hex(peek(rt));
        put("\r\n");
    }
    /* 開始 3 で — 外れの三角形は中央を覆わない */
    {
        D3DRECT all = {0, 0, 8, 8};
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        hr = dev->vtbl->draw_primitive_vb(dev, D3DPT_TRIANGLELIST, vb, 3, 3, 0);
        dev->vtbl->end_scene(dev);
        line("drawvb3", (DWORD)hr);
        put("drawvb3-px=");
        put_hex(peek(rt));
        put("\r\n");
    }
    /* 検査 — NULL のバッファ・未知の種類・0 の頂点数・はみ出す範囲 */
    {
        D3DRECT all = {0, 0, 8, 8};
        dev->vtbl->begin_scene(dev);
        hr = dev->vtbl->draw_primitive_vb(dev, 99, vb, 0, 3, 0);
        line("drawvb-badtype", (DWORD)hr);
        hr = dev->vtbl->draw_primitive_vb(dev, D3DPT_TRIANGLELIST, vb, 0, 0, 0);
        line("drawvb-zero", (DWORD)hr);
        hr = dev->vtbl->draw_primitive_vb(dev, D3DPT_TRIANGLELIST, vb, 6, 6, 0);
        line("drawvb-overrun", (DWORD)hr);
        hr = dev->vtbl->draw_primitive_vb(dev, D3DPT_TRIANGLELIST, vb, 0, 3, 1);
        line("drawvb-flag1", (DWORD)hr);
        dev->vtbl->end_scene(dev);
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    }
    /* 二重の Lock — ロックし直しはどう返すか */
    data = NULL;
    hr = vb->vtbl->lock(vb, 0, &data, &size);
    line("lock2", (DWORD)hr);
    {
        void *d2 = NULL;
        hr = vb->vtbl->lock(vb, 0, &d2, &size);
        line("lock-twice", (DWORD)hr);
    }
    hr = vb->vtbl->unlock(vb);
    line("unlock2", (DWORD)hr);
    /* 索引のある描画 — drawivb-four で読む 4 個目の索引も用意する */
    {
        static const WORD idx[4] = {0, 1, 2, 0};
        D3DRECT all = {0, 0, 8, 8};
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->set_render_state(dev, 22, 1);
        dev->vtbl->begin_scene(dev);
        hr = dev->vtbl->draw_indexed_primitive_vb(dev, D3DPT_TRIANGLELIST, vb, 0, 3, (WORD *)idx, 3, 0);
        dev->vtbl->end_scene(dev);
        line("drawivb", (DWORD)hr);
        put("drawivb-px=");
        put_hex(peek(rt));
        put("\r\n");
        /* 検査 — 未知の種類・0 の索引数・3 の倍数でない索引数 */
        dev->vtbl->begin_scene(dev);
        hr = dev->vtbl->draw_indexed_primitive_vb(dev, 99, vb, 0, 3, (WORD *)idx, 3, 0);
        line("drawivb-badtype", (DWORD)hr);
        hr = dev->vtbl->draw_indexed_primitive_vb(dev, D3DPT_TRIANGLELIST, vb, 0, 3, (WORD *)idx, 0, 0);
        line("drawivb-zero", (DWORD)hr);
        hr = dev->vtbl->draw_indexed_primitive_vb(dev, D3DPT_TRIANGLELIST, vb, 0, 3, (WORD *)idx, 4, 0);
        line("drawivb-four", (DWORD)hr);
        hr = dev->vtbl->draw_indexed_primitive_vb(dev, D3DPT_TRIANGLELIST, vb, 0, 3, (WORD *)idx, 3, 1);
        line("drawivb-flag1", (DWORD)hr);
        dev->vtbl->end_scene(dev);
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    }
    /* ロックしていないのに Unlock */
    hr = vb->vtbl->unlock(vb);
    line("unlock-bare", (DWORD)hr);
    /* GetVertexBufferDesc */
    {
        VBDesc back;
        zero_bytes(&back, sizeof back);
        hr = vb->vtbl->get_desc(vb, &back);
        put("getdesc=");
        put_hex((DWORD)hr);
        put("-size");
        put_hex(back.size);
        put("-caps");
        put_hex(back.caps);
        put("-fvf");
        put_hex(back.fvf);
        put("-numverts");
        put_hex(back.numverts);
        put("\r\n");
    }
    /* 同じ頂点バッファを何度使っても、装置が持つ参照は 1 個。 */
    line("vb-addref", vb->vtbl->add_ref(vb));
    line("vb-release1", vb->vtbl->release(vb));
    /* XYZ+DIFFUSE の頂点バッファ — 変換と z のクリッピングが VB でも効くか */
    {
        VB *xvbm;
        XV *xv;
        DWORD xsize = 0;
        static const WORD xidx[3] = {0, 1, 2};
        D3DRECT all = {0, 0, 8, 8};
        zero_bytes(&vd, sizeof vd);
        vd.size = sizeof vd;
        vd.fvf = D3DFVF_XYZDIFFUSE;
        vd.numverts = 4;
        xvbm = NULL;
        hr = d7->vtbl->create_vertex_buffer(d7, &vd, &xvbm, 0);
        line("cvb-xyz", (DWORD)hr);
        data = NULL;
        hr = xvbm->vtbl->lock(xvbm, 0, &data, &xsize);
        put("lockxyz=");
        put_hex((DWORD)hr);
        put("-size");
        put_hex(xsize);
        put("\r\n");
        xv = (XV *)data;
        xv[0] = xvert(0xbf800000ul, F10, F05, 0xffff0000); /* (-1,1,0.5) */
        xv[1] = xvert(F10, F10, F05, 0xffff0000);
        xv[2] = xvert(0xbf800000ul, 0xbf800000ul, F05, 0xffff0000);
        xv[3] = xvert(0xbf800000ul, 0xbf800000ul, 0xbdcccccdul, 0xffff0000); /* z=-0.1 */
        xvbm->vtbl->unlock(xvbm);
        dev->vtbl->set_render_state(dev, 137, 0);
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        hr = dev->vtbl->draw_primitive_vb(dev, D3DPT_TRIANGLELIST, xvbm, 0, 3, 0);
        dev->vtbl->end_scene(dev);
        line("drawxyzvb", (DWORD)hr);
        /* XYZ の描画で以前のバッファが外れた後、作成した本人の参照を返す。 */
        line("vb-release-final", vb->vtbl->release(vb));
        put("drawxyzvb-px=");
        put_hex(peek(rt));
        put("\r\n");
        /* z=-0.1 の頂点だけでは描けない — VB でも clip 空間の z で切る */
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        hr = dev->vtbl->draw_primitive_vb(dev, D3DPT_TRIANGLELIST, xvbm, 3, 1, 0);
        dev->vtbl->end_scene(dev);
        line("drawxyzvb-zout", (DWORD)hr);
        put("drawxyzvb-zout-px=");
        put_hex(peek(rt));
        put("\r\n");
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        hr = dev->vtbl->draw_indexed_primitive_vb(dev, D3DPT_TRIANGLELIST, xvbm, 0, 3, (WORD *)xidx, 3, 0);
        dev->vtbl->end_scene(dev);
        line("drawixyzvb", (DWORD)hr);
        put("drawixyzvb-px=");
        put_hex(peek(rt));
        put("\r\n");
        line("xyz-release", xvbm->vtbl->release(xvbm));
    }
    /* 作るときの caps は GetVertexBufferDesc に残るか */
    {
        VBDesc asked;
        VB *kept = NULL;
        zero_bytes(&asked, sizeof asked);
        asked.size = sizeof asked;
        asked.caps = 0x800;
        asked.fvf = D3DFVF_TLVERTEX;
        asked.numverts = 4;
        line("cvb-caps", (DWORD)d7->vtbl->create_vertex_buffer(d7, &asked, &kept, 0));
        zero_bytes(&asked, sizeof asked);
        asked.size = 99;
        line("caps-getdesc", (DWORD)kept->vtbl->get_desc(kept, &asked));
        line("caps-size", asked.size);
        line("caps-caps", asked.caps);
        line("caps-optimize", (DWORD)kept->vtbl->optimize(kept, dev, 0));
        {
            void *bytes = NULL;
            line("caps-lock", (DWORD)kept->vtbl->lock(kept, 0, &bytes, NULL));
        }
        line("caps-release", kept->vtbl->release(kept));
    }
    ExitProcess(42);
    ExitProcess(0);
}
