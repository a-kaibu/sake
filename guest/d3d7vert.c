/*
 * Direct3D 7 の変換のパイプライン (D3D2): D3DFVF_XYZ の頂点がどう画面に写るかを測る。
 * 単位の行列での NDC からビューポートへの写像、行列の効き方、w の除算。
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
    HRESULT(WINAPI *draw_indexed_primitive)(DEV *self, DWORD primtype, DWORD fvf, void *verts, DWORD count, void *indices, DWORD icount, DWORD flags);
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
#define D3DPT_TRIANGLELIST 4
#define D3DFVF_XYZ 0x002
#define D3DFVF_DIFFUSE 0x040
#define D3DFVF_SPECULAR 0x080
#define D3DFVF_XYZDIFFUSE (D3DFVF_XYZ | D3DFVF_DIFFUSE)

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

#define F10 0x3f800000ul
#define F05 0x3f000000ul
#define FM05 0xbf000000ul
#define FM1 0xbf800000ul
#define F20 0x40000000ul
#define F30 0x40400000ul

/* XYZ + DIFFUSE の頂点 — 16 バイト */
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

static void ident(DWORD *mat) {
    DWORD i;
    for (i = 0; i < 16; i++) mat[i] = 0;
    mat[0] = F10;
    mat[5] = F10;
    mat[10] = F10;
    mat[15] = F10;
}

/* 描いて読む — ケースの名と頂点と問い合わせる画素 2 つ */
static void draw_case(DEV *dev, SURFACE *rt, const char *tag, XV *verts, DWORD count, DWORD x1, DWORD y1, DWORD x2, DWORD y2) {
    D3DRECT all = {0, 0, 8, 8};
    HRESULT hr;
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    dev->vtbl->begin_scene(dev);
    hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_XYZDIFFUSE, verts, count, 0);
    dev->vtbl->end_scene(dev);
    put(tag);
    put("=");
    put_hex((DWORD)hr);
    put("-a");
    put_hex(peek(rt, x1, y1));
    put("-b");
    put_hex(peek(rt, x2, y2));
    put("\r\n");
}

/* 線分を描いて読む — z のクリッピングの確認用 */
static void draw_line_case(DEV *dev, SURFACE *rt, const char *tag, XV *verts, DWORD x1, DWORD y1, DWORD x2, DWORD y2) {
    D3DRECT all = {0, 0, 8, 8};
    HRESULT hr;
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    dev->vtbl->begin_scene(dev);
    hr = dev->vtbl->draw_primitive(dev, 2, D3DFVF_XYZDIFFUSE, verts, 2, 0);
    dev->vtbl->end_scene(dev);
    put(tag);
    put("=");
    put_hex((DWORD)hr);
    put("-a");
    put_hex(peek(rt, x1, y1));
    put("-b");
    put_hex(peek(rt, x2, y2));
    put("\r\n");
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
    XV verts[3];
    DWORD mat[16];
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
    /* ライティング (137) は既定で有効 — 法線の無い頂点は黒くなる。無効にする */
    hr = dev->vtbl->set_render_state(dev, 137, 0);
    line("lightoff", (DWORD)hr);
    /* 単位行列のまま — NDC の三角形。D3D の NDC は y が上向きで、
       (-1,1) が左上・(1,-1) が右下。全面を覆う大きな三角形を敷く */
    verts[0] = vert(FM1, F10, F05, 0xffff0000); /* (-1, 1) 左上 */
    verts[1] = vert(F30, F10, F05, 0xffff0000); /* (3, 1) はるか右 */
    verts[2] = vert(FM1, 0xc0400000ul, F05, 0xffff0000); /* (-1, -3) はるか下 */
    /* 全面に灯るはず — (2,2) と (5,5) を読む */
    draw_case(dev, rt, "ndc-cover", verts, 3, 2, 2, 5, 5);
    /* 半分だけ — (-1,1),(1,1),(-1,-1) は左上の半分を覆う三角形。
       画面では左上の半分。(1,1) は中央の右、(6,6) は右下で外のはず */
    verts[0] = vert(FM1, F10, F05, 0xffff0000);
    verts[1] = vert(F10, F10, F05, 0xffff0000);
    verts[2] = vert(FM1, FM1, F05, 0xffff0000);
    draw_case(dev, rt, "ndc-half", verts, 3, 1, 1, 6, 6);
    /* カリング — 逆順にすると消えるか (変換後のワインディング) */
    verts[0] = vert(FM1, F10, F05, 0xffff0000);
    verts[1] = vert(FM1, FM1, F05, 0xffff0000);
    verts[2] = vert(F10, F10, F05, 0xffff0000);
    draw_case(dev, rt, "ndc-rev", verts, 3, 1, 1, 6, 6);
    /* world (種類 2? — D3DTRANSFORMSTATETYPE: 2=VIEW・3=PROJECTION か。1=WORLD のはず)
       に平行移動 x+1.0 (NDC なので画面の半分右へ) を掛ける */
    ident(mat);
    mat[12] = F10; /* 平行移動の x — 行優先で mat[3][0] か mat[0][3] かは測定で分かる */
    hr = dev->vtbl->set_transform(dev, 2, mat);
    line("settr-world", (DWORD)hr);
    verts[0] = vert(FM1, F10, F05, 0xffff0000);
    verts[1] = vert(F10, F10, F05, 0xffff0000);
    verts[2] = vert(FM1, FM1, F05, 0xffff0000);
    /* x+1 されると三角形は右に半分ずれる — (5,1) は灯り、(1,1) はどうか */
    draw_case(dev, rt, "world-shift", verts, 3, 5, 1, 1, 1);
    /* 単位に戻す */
    ident(mat);
    dev->vtbl->set_transform(dev, 2, mat);
    /* z が w に効くか — 投影 (種類 3) で w = z にする行列。
       z=0.5 の頂点は w=0.5 になり、位置が 2 倍に引き伸ばされるはず */
    ident(mat);
    mat[11] = F20;  /* w に 2 z を入れる — z/w = 0.5 で遠面から離れる */
    mat[15] = 0;    /* w には 1 を足さない */
    hr = dev->vtbl->set_transform(dev, 3, mat);
    line("settr-proj", (DWORD)hr);
    verts[0] = vert(FM1, F10, F10, 0xffff0000);
    verts[1] = vert(F30, F10, F10, 0xffff0000);
    verts[2] = vert(FM1, 0xc0400000ul, F10, 0xffff0000);
    /* z = 2 なので w = 2 — 位置が半分に縮む。覆う三角形は (-0.5,0.5),(1.5,0.5),(-0.5,-1.5)。
       (1,1) は外に出るはずで、(5,2) は中に残るはず */
    draw_case(dev, rt, "proj-w", verts, 3, 1, 1, 4, 3);
    /* 戻す */
    ident(mat);
    dev->vtbl->set_transform(dev, 3, mat);
    /* z のクリッピング — 単位行列なので z がそのまま NDC の z。まず全部が外の三角形 */
    verts[0] = vert(FM1, F10, 0xbdcccccdul, 0xffff0000); /* z=-0.1 */
    verts[1] = vert(F10, F10, 0xbdcccccdul, 0xffff0000);
    verts[2] = vert(FM1, FM1, 0xbdcccccdul, 0xffff0000);
    draw_case(dev, rt, "znear-all", verts, 3, 1, 1, 1, 6);
    verts[0] = vert(FM1, F10, 0x3f8ccccdul, 0xffff0000); /* z=1.1 */
    verts[1] = vert(F10, F10, 0x3f8ccccdul, 0xffff0000);
    verts[2] = vert(FM1, FM1, 0x3f8ccccdul, 0xffff0000);
    draw_case(dev, rt, "zfar-all", verts, 3, 1, 1, 1, 6);
    /* 境界 — z=0 と z=1 */
    verts[0] = vert(FM1, F10, 0, 0xffff0000);
    verts[1] = vert(F10, F10, 0, 0xffff0000);
    verts[2] = vert(FM1, FM1, 0, 0xffff0000);
    draw_case(dev, rt, "zzero", verts, 3, 1, 1, 1, 6);
    verts[0] = vert(FM1, F10, F10, 0xffff0000);
    verts[1] = vert(F10, F10, F10, 0xffff0000);
    verts[2] = vert(FM1, FM1, F10, 0xffff0000);
    draw_case(dev, rt, "zone", verts, 3, 1, 1, 1, 6);
    /* 一部が外 — 上の二つは z=0.5、下の一つは z=-0.5 / 1.5。
       切るなら下の (1,6) は灯らず、上の (1,1) は灯る */
    verts[0] = vert(FM1, F10, F05, 0xffff0000);
    verts[1] = vert(F10, F10, F05, 0xffff0000);
    verts[2] = vert(FM1, FM1, FM05, 0xffff0000);
    draw_case(dev, rt, "znear-part", verts, 3, 1, 1, 1, 6);
    verts[0] = vert(FM1, F10, F05, 0xffff0000);
    verts[1] = vert(F10, F10, F05, 0xffff0000);
    verts[2] = vert(FM1, FM1, 0x3fc00000ul, 0xffff0000); /* z=1.5 */
    draw_case(dev, rt, "zfar-part", verts, 3, 1, 1, 1, 6);
    /* 透視のある clip — w=z+1。z=0 の切り口は clip 空間で補間しないとずれる */
    ident(mat);
    mat[11] = F10; /* w に z を足す */
    mat[15] = F10; /* w に 1 を足す */
    dev->vtbl->set_transform(dev, 3, mat);
    verts[0] = vert(FM1, F10, F05, 0xffff0000);
    verts[1] = vert(F10, F10, F05, 0xffff0000);
    verts[2] = vert(FM1, FM1, FM05, 0xffff0000);
    draw_case(dev, rt, "zpersp-part", verts, 3, 2, 2, 2, 6);
    ident(mat);
    dev->vtbl->set_transform(dev, 3, mat);
    /* 線分も z で切る — 上は z=0.5、下は z=-0.5 / 1.5 */
    verts[0] = vert(FM05, F10, F05, 0xffff0000);
    verts[1] = vert(FM05, FM1, FM05, 0xffff0000);
    draw_line_case(dev, rt, "zline-near", verts, 2, 1, 2, 6);
    verts[0] = vert(FM05, F10, F05, 0xffff0000);
    verts[1] = vert(FM05, FM1, 0x3fc00000ul, 0xffff0000);
    draw_line_case(dev, rt, "zline-far", verts, 2, 1, 2, 6);
    /* 検査 — FVF の XYZ だけ (DIFFUSE なし) は？ */
    {
        static const DWORD xyzonly[3][3] = {
            {FM1, F10, F05}, {F10, F10, F05}, {FM1, FM1, F05},
        };
        D3DRECT all = {0, 0, 8, 8};
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_XYZ, (void *)xyzonly, 3, 0);
        dev->vtbl->end_scene(dev);
        put("draw-xyzonly=");
        put_hex((DWORD)hr);
        put("-px");
        put_hex(peek(rt, 1, 1));
        put("\r\n");
    }
    /* XYZ+DIFFUSE+SPECULAR は？ — 20 バイトの頂点 */
    {
        static const DWORD xyzds[3][5] = {
            {FM1, F10, F05, 0xff00ff00, 0},
            {F10, F10, F05, 0xff00ff00, 0},
            {FM1, FM1, F05, 0xff00ff00, 0},
        };
        D3DRECT all = {0, 0, 8, 8};
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_XYZ | D3DFVF_DIFFUSE | D3DFVF_SPECULAR, (void *)xyzds, 3, 0);
        dev->vtbl->end_scene(dev);
        put("draw-xyzds=");
        put_hex((DWORD)hr);
        put("-px");
        put_hex(peek(rt, 1, 1));
        put("\r\n");
    }
    /* 索引のある XYZ — 同じ小さい三角形を索引で指して描く */
    {
        static const DWORD xyzds[3][5] = {
            {FM1, F10, F05, 0xff00ff00, 0},
            {F10, F10, F05, 0xff00ff00, 0},
            {FM1, FM1, F05, 0xff00ff00, 0},
        };
        unsigned short idx[3];
        D3DRECT all = {0, 0, 8, 8};
        idx[0] = 0;
        idx[1] = 1;
        idx[2] = 2;
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        hr = dev->vtbl->draw_indexed_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_XYZ | D3DFVF_DIFFUSE | D3DFVF_SPECULAR, (void *)xyzds, 3, idx, 3, 0);
        dev->vtbl->end_scene(dev);
        put("draw-idxxyz=");
        put_hex((DWORD)hr);
        put("-px");
        put_hex(peek(rt, 1, 1));
        put("\r\n");
    }
    /* ライティングのステート — 137 か 27 か、既定は？ */
    {
        DWORD value = 0xaa;
        hr = dev->vtbl->get_render_state(dev, 137, &value);
        put("rs137=");
        put_hex((DWORD)hr);
        put("-v");
        put_hex(value);
        put("\r\n");
        value = 0xaa;
        hr = dev->vtbl->get_render_state(dev, 28, &value);
        put("rs28=");
        put_hex((DWORD)hr);
        put("-v");
        put_hex(value);
        put("\r\n");
    }
    ExitProcess(42);
    return 0;
}
