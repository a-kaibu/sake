/*
 * Direct3D 7 のフォグ: テーブルフォグ (linear/exp/exp2) と頂点フォグの規則を測る。
 * FOGENABLE=28 FOGCOLOR=34 FOGTABLEMODE=35 FOGSTART=36 FOGEND=37 FOGDENSITY=38。
 *
 * 出力には実行のたびに変わる値 (アドレス) を含めない。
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

struct D7V {
    UNKNOWN(D7);
    void *enum_devices;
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
    void *set_texture;
    void *get_texture_stage_state;
    void *set_texture_stage_state;
    void *validate_device;
    void *apply_state_block;
    void *capture_state_block;
    void *delete_state_block;
    void *create_state_block;
    void *load;
    void *light_enable;
    void *get_light_enable;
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
#define D3DFVF_XYZRHW 0x004
#define D3DFVF_DIFFUSE 0x040
#define D3DFVF_SPECULAR 0x080
#define FVF_RHWDS (D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_SPECULAR)
#define FVF_XYZD (D3DFVF_XYZ | D3DFVF_DIFFUSE)

#define FOGENABLE 28
#define FOGCOLOR 34
#define FOGTABLEMODE 35
#define FOGSTART 36
#define FOGEND 37
#define FOGDENSITY 38
#define LIGHTING 137

/* D3DFOGMODE */
#define FOG_NONE 0
#define FOG_EXP 1
#define FOG_EXP2 2
#define FOG_LINEAR 3

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

#define F00 0x00000000ul
#define F10 0x3f800000ul
#define F05 0x3f000000ul
#define F025 0x3e800000ul
#define F075 0x3f400000ul
#define F20 0x40000000ul

#define WHITE 0xfffffffful
#define RED 0xffff0000ul

/* XYZRHW + DIFFUSE + SPECULAR — 24 バイト */
typedef struct {
    DWORD x;
    DWORD y;
    DWORD z;
    DWORD rhw;
    DWORD diffuse;
    DWORD specular;
} RV;

static RV rvert(DWORD x, DWORD y, DWORD z, DWORD rhw, DWORD diffuse, DWORD specular) {
    RV v;
    v.x = x;
    v.y = y;
    v.z = z;
    v.rhw = rhw;
    v.diffuse = diffuse;
    v.specular = specular;
    return v;
}

/* XYZ + DIFFUSE — 16 バイト */
typedef struct {
    DWORD x;
    DWORD y;
    DWORD z;
    DWORD diffuse;
} XV;

static XV xvert(DWORD x, DWORD y, DWORD z, DWORD diffuse) {
    XV v;
    v.x = x;
    v.y = y;
    v.z = z;
    v.diffuse = diffuse;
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

/* 頂点フォグのケース — XYZRHW の三角形で画素 (3,3) を覆い、specular の alpha を掃引 */
static void vfog_case(DEV *dev, SURFACE *rt, const char *tag, DWORD alpha) {
    D3DRECT all = {0, 0, 8, 8};
    RV verts[3];
    HRESULT hr;
    DWORD spec = alpha << 24;
    /* (2,2),(8,2),(2,8) — 画素 (3,3) を内部に確実に覆う */
    verts[0] = rvert(F20, F20, 0, F10, WHITE, spec);
    verts[1] = rvert(0x41000000ul, F20, 0, F10, WHITE, spec);
    verts[2] = rvert(F20, 0x41000000ul, 0, F10, WHITE, spec);
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    dev->vtbl->begin_scene(dev);
    hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, FVF_RHWDS, verts, 3, 0);
    dev->vtbl->end_scene(dev);
    put(tag);
    put("=");
    put_hex((DWORD)hr);
    put("-px");
    put_hex(peek(rt, 3, 3));
    put("\r\n");
}

/* テーブルフォグのケース — XYZ の全面三角形、頂点の z を一様にして中央を読む */
static void tfog_case(DEV *dev, SURFACE *rt, const char *tag, DWORD z) {
    D3DRECT all = {0, 0, 8, 8};
    XV verts[3];
    HRESULT hr;
    DWORD mx = 0xbf800000ul; /* -1 */
    DWORD p1 = F10;
    DWORD p3 = 0x40400000ul; /* 3 */
    DWORD m3 = 0xc0400000ul; /* -3 */
    verts[0] = xvert(mx, p1, z, WHITE);
    verts[1] = xvert(p3, p1, z, WHITE);
    verts[2] = xvert(mx, m3, z, WHITE);
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    dev->vtbl->begin_scene(dev);
    hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, FVF_XYZD, verts, 3, 0);
    dev->vtbl->end_scene(dev);
    put(tag);
    put("=");
    put_hex((DWORD)hr);
    put("-px");
    put_hex(peek(rt, 3, 3));
    put("\r\n");
}

/* 頂点で z の違う三角形 — フォグ係数の補間を測る。v0 は z0、他は z1 */
static void tfog_slope(DEV *dev, SURFACE *rt, const char *tag, DWORD z0, DWORD z1) {
    D3DRECT all = {0, 0, 8, 8};
    XV verts[3];
    HRESULT hr;
    DWORD mx = 0xbf800000ul;
    DWORD p1 = F10;
    DWORD p3 = 0x40400000ul;
    DWORD m3 = 0xc0400000ul;
    verts[0] = xvert(mx, p1, z0, WHITE);
    verts[1] = xvert(p3, p1, z1, WHITE);
    verts[2] = xvert(mx, m3, z1, WHITE);
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    dev->vtbl->begin_scene(dev);
    hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, FVF_XYZD, verts, 3, 0);
    dev->vtbl->end_scene(dev);
    put(tag);
    put("=");
    put_hex((DWORD)hr);
    put("-px");
    put_hex(peek(rt, 3, 3));
    put("\r\n");
}

static void rs_read(DEV *dev, const char *tag, DWORD state) {
    DWORD value = 0xdeadbeef;
    HRESULT hr = dev->vtbl->get_render_state(dev, state, &value);
    put(tag);
    put("=");
    put_hex((DWORD)hr);
    put("-v");
    put_hex(value);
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
    DWORD ident[16] = {F10, 0, 0, 0, 0, F10, 0, 0, 0, 0, F10, 0, 0, 0, 0, F10};
    DWORD alphas[5] = {0x00, 0x40, 0x80, 0xc0, 0xff};
    const char *tags[5] = {"vf-a00", "vf-a40", "vf-a80", "vf-ac0", "vf-aff"};
    int i;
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

    /* 既定値の読み取り */
    rs_read(dev, "rs28", FOGENABLE);
    rs_read(dev, "rs34", FOGCOLOR);
    rs_read(dev, "rs35", FOGTABLEMODE);
    rs_read(dev, "rs36", FOGSTART);
    rs_read(dev, "rs37", FOGEND);
    rs_read(dev, "rs38", FOGDENSITY);

    /* 変換を恒等に、ライティングを消す */
    dev->vtbl->set_transform(dev, 1, ident);
    dev->vtbl->set_transform(dev, 2, ident);
    dev->vtbl->set_transform(dev, 3, ident);
    dev->vtbl->set_render_state(dev, LIGHTING, 0);

    /* 頂点フォグ — FOGTABLEMODE=NONE (既定) のまま FOGENABLE=1。フォグ色は赤 */
    dev->vtbl->set_render_state(dev, FOGCOLOR, RED);
    dev->vtbl->set_render_state(dev, FOGENABLE, 1);
    for (i = 0; i < 5; i++) vfog_case(dev, rt, tags[i], alphas[i]);

    /* フォグを消した基線 */
    dev->vtbl->set_render_state(dev, FOGENABLE, 0);
    vfog_case(dev, rt, "vf-nofog", 0x00);
    dev->vtbl->set_render_state(dev, FOGENABLE, 1);

    /* フォグ色を緑に — 色が効くことの確認 */
    dev->vtbl->set_render_state(dev, FOGCOLOR, 0xff00ff00ul);
    vfog_case(dev, rt, "vf-green", 0x80);
    dev->vtbl->set_render_state(dev, FOGCOLOR, RED);

    /* テーブルフォグ linear — start 0 end 1 (ビットは浮動小数点) */
    dev->vtbl->set_render_state(dev, FOGTABLEMODE, FOG_LINEAR);
    dev->vtbl->set_render_state(dev, FOGSTART, F00);
    dev->vtbl->set_render_state(dev, FOGEND, F10);
    tfog_case(dev, rt, "tl-z0", F00);
    tfog_case(dev, rt, "tl-z025", F025);
    tfog_case(dev, rt, "tl-z05", F05);
    tfog_case(dev, rt, "tl-z075", F075);
    tfog_case(dev, rt, "tl-z1", F10);
    tfog_case(dev, rt, "tl-z2", F20);

    /* 補間 — v0 だけ z0、他は z1。中央では重みが混ざる */
    tfog_slope(dev, rt, "tls-0-1", F00, F10);

    /* exp — density 1 */
    dev->vtbl->set_render_state(dev, FOGTABLEMODE, FOG_EXP);
    dev->vtbl->set_render_state(dev, FOGDENSITY, F10);
    tfog_case(dev, rt, "te-z0", F00);
    tfog_case(dev, rt, "te-z05", F05);
    tfog_case(dev, rt, "te-z1", F10);

    /* exp2 — density 1 */
    dev->vtbl->set_render_state(dev, FOGTABLEMODE, FOG_EXP2);
    tfog_case(dev, rt, "te2-z05", F05);
    tfog_case(dev, rt, "te2-z1", F10);

    /* density の効き — exp で density 2 */
    dev->vtbl->set_render_state(dev, FOGTABLEMODE, FOG_EXP);
    dev->vtbl->set_render_state(dev, FOGDENSITY, F20);
    tfog_case(dev, rt, "ted2-z05", F05);

    /* z の正体 — 投影で z を 2 倍に掛けると画面深度は変わるが視空間の z は同じ。
       linear start0 end1 z=0.25: 視空間なら 0.75、画面深度なら 0.5 */
    {
        DWORD proj[16] = {F10, 0, 0, 0, 0, F10, 0, 0, 0, 0, F20, 0, 0, 0, 0, F10};
        dev->vtbl->set_render_state(dev, FOGTABLEMODE, FOG_LINEAR);
        dev->vtbl->set_render_state(dev, FOGDENSITY, F10);
        dev->vtbl->set_transform(dev, 3, proj);
        tfog_case(dev, rt, "tlproj-z025", F025);
        dev->vtbl->set_transform(dev, 3, ident);
    }

    /* clip-z か z/w か — w を 2 に固定する投影。z=0.5 で clip z=0.5・z/w=0.25 */
    {
        DWORD projw[16] = {F10, 0, 0, 0, 0, F10, 0, 0, 0, 0, F10, 0, 0, 0, 0, F20};
        dev->vtbl->set_render_state(dev, FOGTABLEMODE, FOG_LINEAR);
        dev->vtbl->set_transform(dev, 3, projw);
        tfog_case(dev, rt, "tlw2-z05", F05);
        dev->vtbl->set_transform(dev, 3, ident);
    }

    /* XYZRHW の頂点にテーブルフォグ — z は画面深度そのもののはず */
    dev->vtbl->set_render_state(dev, FOGTABLEMODE, FOG_LINEAR);
    {
        D3DRECT all2 = {0, 0, 8, 8};
        RV verts[3];
        DWORD spec = 0xff000000ul;
        verts[0] = rvert(F20, F20, F05, F10, WHITE, spec);
        verts[1] = rvert(0x41000000ul, F20, F05, F10, WHITE, spec);
        verts[2] = rvert(F20, 0x41000000ul, F05, F10, WHITE, spec);
        dev->vtbl->clear(dev, 1, &all2, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, FVF_RHWDS, verts, 3, 0);
        dev->vtbl->end_scene(dev);
        put("tlrhw-z05=0-px");
        put_hex(peek(rt, 3, 3));
        put("\r\n");
        /* rhw=2 — z がそのまま効くなら同じ、z*w なら違う */
        verts[0].rhw = F20;
        verts[1].rhw = F20;
        verts[2].rhw = F20;
        dev->vtbl->clear(dev, 1, &all2, D3DCLEAR_TARGET, 0, 0, 0);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, FVF_RHWDS, verts, 3, 0);
        dev->vtbl->end_scene(dev);
        put("tlrhw2-z05=0-px");
        put_hex(peek(rt, 3, 3));
        put("\r\n");
    }

    /* 頂点ごとか画素ごとか — exp で v0 だけ z=0、他 z=1。
       頂点ごと補間なら w0*1+(1-w0)*exp(-1)、画素ごとなら exp(-z_at_pixel) */
    dev->vtbl->set_render_state(dev, FOGTABLEMODE, FOG_EXP);
    tfog_slope(dev, rt, "tes-0-1", F00, F10);

    /* 負の z — 視空間で裏でもフォグは効くか */
    {
        DWORD mz = 0xbf000000ul; /* -0.5 */
        dev->vtbl->set_render_state(dev, FOGTABLEMODE, FOG_LINEAR);
        tfog_case(dev, rt, "tl-zneg", mz);
    }

    /* 後始末 */
    dev->vtbl->set_render_state(dev, FOGTABLEMODE, FOG_NONE);
    dev->vtbl->set_render_state(dev, FOGENABLE, 0);
    tfog_case(dev, rt, "tl-nofog", F05);

    ExitProcess(42);
    return 0;
}
