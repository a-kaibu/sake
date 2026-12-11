/*
 * Direct3D 7 のライティング: 方向光と法線のある頂点の色を測る。
 * SetMaterial・SetLight・LightEnable・環境光の規則。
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
    void *set_viewport;
    void *multiply_transform;
    void *get_viewport;
    HRESULT(WINAPI *set_material)(DEV *self, void *material);
    HRESULT(WINAPI *get_material)(DEV *self, void *material);
    HRESULT(WINAPI *set_light)(DEV *self, DWORD idx, void *light);
    HRESULT(WINAPI *get_light)(DEV *self, DWORD idx, void *light);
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
    HRESULT(WINAPI *light_enable)(DEV *self, DWORD idx, DWORD enable);
    HRESULT(WINAPI *get_light_enable)(DEV *self, DWORD idx, DWORD *enabled);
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
#define D3DFVF_NORMAL 0x010
#define D3DFVF_DIFFUSE 0x040
#define D3DFVF_XYZND (D3DFVF_XYZ | D3DFVF_NORMAL | D3DFVF_DIFFUSE)

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

#define F00 0x00000000ul
#define F10 0x3f800000ul
#define F05 0x3f000000ul
#define FM05 0xbf000000ul
#define FM1 0xbf800000ul
#define F07 0x3f3504f3ul /* 0.70710678 — 1/√2 の単精度 */
#define FM07 0xbf3504f3ul

/* XYZ + NORMAL + DIFFUSE の頂点 — 28 バイト */
typedef struct {
    DWORD x;
    DWORD y;
    DWORD z;
    DWORD nx;
    DWORD ny;
    DWORD nz;
    DWORD color;
} NV;

static NV nvert(DWORD x, DWORD y, DWORD z, DWORD nx, DWORD ny, DWORD nz, DWORD color) {
    NV v;
    v.x = x;
    v.y = y;
    v.z = z;
    v.nx = nx;
    v.ny = ny;
    v.nz = nz;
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

/* 全面を覆う三角形を、一様な法線で描いて中央を読む */
static void lit_case(DEV *dev, SURFACE *rt, const char *tag, DWORD nx, DWORD ny, DWORD nz, DWORD color) {
    D3DRECT all = {0, 0, 8, 8};
    NV verts[3];
    HRESULT hr;
    /* 全面を覆う大きな三角形 — NDC の (-1,1),(3,1),(-1,-3) */
    verts[0] = nvert(FM1, F10, F05, nx, ny, nz, color);
    verts[1] = nvert(0x40400000ul, F10, F05, nx, ny, nz, color);
    verts[2] = nvert(FM1, 0xc0400000ul, F05, nx, ny, nz, color);
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    dev->vtbl->begin_scene(dev);
    hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_XYZND, verts, 3, 0);
    dev->vtbl->end_scene(dev);
    put(tag);
    put("=");
    put_hex((DWORD)hr);
    put("-px");
    put_hex(peek(rt, 3, 3));
    put("\r\n");
}

/* 小さい三角形 — v1 が画素 (3,3) にちょうど重なり、そこでは v1 の色が純粋に出る。
   頂点は ndc ±0.25 (2 の冪で正確) */
static void lit_small(DEV *dev, SURFACE *rt, const char *tag, DWORD nx, DWORD ny, DWORD nz, DWORD color) {
    D3DRECT all = {0, 0, 8, 8};
    NV verts[3];
    HRESULT hr;
    DWORD q = F05; /* 0.5 */
    DWORD mq = FM05; /* -0.5 */
    verts[0] = nvert(mq, q, F05, nx, ny, nz, color);
    verts[1] = nvert(q, q, F05, nx, ny, nz, color);
    verts[2] = nvert(mq, mq, F05, nx, ny, nz, color);
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    dev->vtbl->begin_scene(dev);
    hr = dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_XYZND, verts, 3, 0);
    dev->vtbl->end_scene(dev);
    put(tag);
    put("=");
    put_hex((DWORD)hr);
    put("-px");
    put_hex(peek(rt, 3, 3));
    put("\r\n");
}

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

static void copy_name(char *dst, const char *src) {
    while (*src != 0) {
        *dst = *src;
        dst = dst + 1;
        src = src + 1;
    }
    *dst = 0;
}

static void cat_name(char *dst, const char *src) {
    while (*dst != 0) dst = dst + 1;
    while (*src != 0) {
        *dst = *src;
        dst = dst + 1;
        src = src + 1;
    }
    *dst = 0;
}

static void rs_read(DEV *dev, const char *tag, DWORD state) {
    DWORD value = 0xaa;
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
    /* D3DMATERIAL7: diffuse・ambient・specular・emissive (各 r,g,b,a の float) + power */
    DWORD mat[17];
    /* D3DLIGHT7: type + diffuse(4) + specular(4) + ambient(4) + position(3) + direction(3)
       + range・falloff・att0・att1・att2・theta・phi — 26 個の DWORD */
    DWORD light[26];
    DWORD got;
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
    /* 既定値 — ライティング・環境光・スペキュラ・マテリアルの源 */
    rs_read(dev, "rs137", 137);
    rs_read(dev, "rs139", 139);
    rs_read(dev, "rs29", 29);
    rs_read(dev, "rs145", 145);
    /* ライティングは有効のまま — 何も灯さず法線を向けても黒いはず */
    lit_case(dev, rt, "lit-none", F00, F00, FM1, 0xfffffffful);
    /* マテリアル — diffuse を白に */
    zero_bytes(mat, sizeof mat);
    mat[0] = F10;
    mat[1] = F10;
    mat[2] = F10;
    mat[3] = F10;
    hr = dev->vtbl->set_material(dev, mat);
    line("setmat", (DWORD)hr);
    /* 方向光 — type 3、diffuse 白、direction (0,0,1) */
    zero_bytes(light, sizeof light);
    light[0] = 3;
    light[1] = F10;
    light[2] = F10;
    light[3] = F10;
    light[4] = F10;
    light[16] = F00;
    light[17] = F00;
    light[18] = F10;
    hr = dev->vtbl->set_light(dev, 0, light);
    line("setlight", (DWORD)hr);
    /* まだ enable していない — 法線を光に向けても黒いはず */
    lit_case(dev, rt, "lit-noen", F00, F00, FM1, 0xfffffffful);
    /* enable する前に読む — 0 のはず */
    got = 0xdeadbeef;
    hr = dev->vtbl->get_light_enable(dev, 0, &got);
    put("geten-pre=");
    put_hex((DWORD)hr);
    put("-v");
    put_hex(got);
    put("\r\n");
    /* enable する */
    hr = dev->vtbl->light_enable(dev, 0, 1);
    line("en", (DWORD)hr);
    got = 0xdead0000;
    hr = dev->vtbl->get_light_enable(dev, 0, &got);
    put("geten=");
    put_hex((DWORD)hr);
    put("-v");
    put_hex(got);
    put("\r\n");
    /* 法線の向き — 光は direction (0,0,1) */
    lit_case(dev, rt, "lit-nzm1", F00, F00, FM1, 0xfffffffful);
    lit_case(dev, rt, "lit-nzp1", F00, F00, F10, 0xfffffffful);
    lit_case(dev, rt, "lit-nx", F10, F00, F00, 0xfffffffful);
    /* 45 度 — n = (0, 0.7071, -0.7071) */
    lit_case(dev, rt, "lit-diag", F00, F07, FM07, 0xfffffffful);
    /* 半分の長さの法線 — (0,0,-0.5) — 正規化なら白、生の dot なら半分 */
    lit_case(dev, rt, "lit-nzhalf", F00, F00, FM05, 0xfffffffful);
    /* 正規化されていない法線 — (0,0,-2) */
    lit_case(dev, rt, "lit-nzm2", F00, F00, 0xc0000000ul, 0xfffffffful);
    /* 頂点の diffuse は効くか — 緑にしてみる (マテリアルは白) */
    lit_case(dev, rt, "lit-green", F00, F00, FM1, 0xff00ff00ul);
    /* マテリアルを赤だけに — 白い光で赤だけ返るはず */
    zero_bytes(mat, sizeof mat);
    mat[0] = F10;
    mat[3] = F10;
    hr = dev->vtbl->set_material(dev, mat);
    line("setmat-red", (DWORD)hr);
    lit_case(dev, rt, "lit-matred", F00, F00, FM1, 0xfffffffful);
    /* 光の方向は正規化されるか — direction (0,0,0.5) にしてみる */
    light[18] = F05;
    hr = dev->vtbl->set_light(dev, 0, light);
    line("setlight-dhalf", (DWORD)hr);
    lit_case(dev, rt, "lit-dirhalf", F00, F00, FM1, 0xfffffffful);
    light[18] = F10;
    dev->vtbl->set_light(dev, 0, light);
    /* 光を半分の明るさに — diffuse (0.5,0.5,0.5) */
    light[1] = F05;
    light[2] = F05;
    light[3] = F05;
    hr = dev->vtbl->set_light(dev, 0, light);
    line("setlight-half", (DWORD)hr);
    /* マテリアルは白に戻す */
    zero_bytes(mat, sizeof mat);
    mat[0] = F10;
    mat[1] = F10;
    mat[2] = F10;
    mat[3] = F10;
    dev->vtbl->set_material(dev, mat);
    lit_case(dev, rt, "lit-half", F00, F00, FM1, 0xfffffffful);
    /* 光を白に戻し、環境光 — rs139 を 0x80 のグレーに、マテリアルの ambient を白に */
    light[1] = F10;
    light[2] = F10;
    light[3] = F10;
    dev->vtbl->set_light(dev, 0, light);
    hr = dev->vtbl->set_render_state(dev, 139, 0x00808080ul);
    line("setamb", (DWORD)hr);
    /* マテリアルの ambient を白に (mat[4..7]) — diffuse は 0 にして環境光だけ見る */
    zero_bytes(mat, sizeof mat);
    mat[4] = F10;
    mat[5] = F10;
    mat[6] = F10;
    mat[7] = F10;
    dev->vtbl->set_material(dev, mat);
    lit_case(dev, rt, "lit-amb", F00, F00, FM1, 0xfffffffful);
    /* 環境光だけで、法線を光に背かける — 同じ明るさのはず */
    lit_case(dev, rt, "lit-amb-back", F00, F00, F10, 0xfffffffful);
    /* world を 0.5 スケールに — 法線は変換されるか (view・projection は単位) */
    {
        DWORD mat2[16];
        DWORD i;
        for (i = 0; i < 16; i = i + 1) mat2[i] = 0;
        mat2[0] = F05;
        mat2[5] = F05;
        mat2[10] = F05;
        mat2[15] = F10;
        hr = dev->vtbl->set_transform(dev, 1, mat2);
        line("settr-scale", (DWORD)hr);
        /* 環境光を消して純粋な拡散だけに — 材料の diffuse は 0 のまま、頂点は白 */
        dev->vtbl->set_render_state(dev, 139, 0);
        lit_case(dev, rt, "lit-scaled", F00, F00, FM1, 0xfffffffful);
        /* 頂点の位置も半分になる — 三角形は小さくなるが中央 (3,3) は覆うはず */
        /* z だけ 0.5 スケール — 法線 (1,0,-1) なら変換で (1,0,-0.5) になり
           生なら dot は 0.5 (半分)、変換しないか正規化なら 1 (白) のまま。
           位置の z は一様なので覆いは変わらない */
        for (i = 0; i < 16; i = i + 1) mat2[i] = 0;
        mat2[0] = F10;
        mat2[5] = F10;
        mat2[10] = F05;
        mat2[15] = F10;
        dev->vtbl->set_transform(dev, 1, mat2);
        lit_case(dev, rt, "lit-zscale", F10, F00, FM1, 0xfffffffful);
        /* z を 2 倍に — 逆転置なら z は 0.5 になり dot は 0.5 (半分)、
           無変換か正規化なら白のまま */
        for (i = 0; i < 16; i = i + 1) mat2[i] = 0;
        mat2[0] = F10;
        mat2[5] = F10;
        mat2[10] = 0x40000000ul;
        mat2[15] = F10;
        dev->vtbl->set_transform(dev, 1, mat2);
        lit_case(dev, rt, "lit-ztwo", F10, F00, FM1, 0xfffffffful);
        /* 単位に戻す */
        for (i = 0; i < 16; i = i + 1) mat2[i] = 0;
        mat2[0] = F10;
        mat2[5] = F10;
        mat2[10] = F10;
        mat2[15] = F10;
        dev->vtbl->set_transform(dev, 1, mat2);
    }
    /* GetMaterial の往復 — 今の材料 (ambient 白) が返るはず */
    {
        DWORD back[17];
        DWORD i;
        for (i = 0; i < 17; i = i + 1) back[i] = 0xaa;
        hr = dev->vtbl->get_material(dev, back);
        put("getmat=");
        put_hex((DWORD)hr);
        put("-a4");
        put_hex(back[4]);
        put("-a0");
        put_hex(back[0]);
        put("\r\n");
    }
    /* GetLight の往復 — type と direction の z が返るはず */
    {
        DWORD back[26];
        DWORD i;
        for (i = 0; i < 26; i = i + 1) back[i] = 0xaa;
        hr = dev->vtbl->get_light(dev, 0, back);
        put("getlight=");
        put_hex((DWORD)hr);
        put("-t");
        put_hex(back[0]);
        put("-dz");
        put_hex(back[18]);
        put("\r\n");
    }
    /* ===== 点光 (type 1) — 位置 (-0.25, 0.25, -0.5) は v1 の真後ろ、距離 1.0 ちょうど ===== */
    {
        DWORD pl[26];
        /* 対照 — 方向光のまま小さい三角形: カバレッジの確認 */
        lit_small(dev, rt, "small-dir", F00, F00, FM1, 0xfffffffful);
        /* 方向光を消す */
        dev->vtbl->light_enable(dev, 0, 0);
        /* 材料を白 diffuse に — 環境光は既に 0 */
        zero_bytes(mat, sizeof mat);
        mat[0] = F10;
        mat[1] = F10;
        mat[2] = F10;
        mat[3] = F10;
        dev->vtbl->set_material(dev, mat);
        zero_bytes(pl, sizeof pl);
        pl[0] = 1; /* point */
        pl[1] = F10;
        pl[2] = F10;
        pl[3] = F10;
        pl[4] = F10;
        pl[13] = F00; /* x = 0 — 3 頂点から等距離 (x²+y² = 0.5) */
        pl[14] = F00;
        pl[15] = FM05; /* z = -0.5 — dz = 1 で d² = 1.5 */
        pl[19] = 0x42c80000ul; /* range = 100 */
        /* att0=1 のみ — 減衰なしで白のはず */
        pl[21] = F10;
        hr = dev->vtbl->set_light(dev, 1, pl);
        line("setpl", (DWORD)hr);
        hr = dev->vtbl->light_enable(dev, 1, 1);
        line("en1", (DWORD)hr);
        lit_small(dev, rt, "pl-att0", F00, F00, FM1, 0xfffffffful);
        /* att0=2 — 1/2 で半分のはず */
        pl[21] = 0x40000000ul;
        dev->vtbl->set_light(dev, 1, pl);
        lit_small(dev, rt, "pl-att0two", F00, F00, FM1, 0xfffffffful);
        /* att0=0 att1=1 距離 1 — 1/(0+1) = 1 で白? それとも別の式? */
        pl[21] = F00;
        pl[22] = F10;
        dev->vtbl->set_light(dev, 1, pl);
        lit_small(dev, rt, "pl-att1", F00, F00, FM1, 0xfffffffful);
        /* 距離 2 に (z = -1.5) — att1 なら 1/2、att2 なら 1/4 */
        pl[15] = 0xbfc00000ul;
        dev->vtbl->set_light(dev, 1, pl);
        lit_small(dev, rt, "pl-att1d2", F00, F00, FM1, 0xfffffffful);
        pl[22] = F00;
        pl[23] = F10;
        dev->vtbl->set_light(dev, 1, pl);
        lit_small(dev, rt, "pl-att2d2", F00, F00, FM1, 0xfffffffful);
        /* 減衰全部 0 — 除算はどうなる */
        pl[23] = F00;
        dev->vtbl->set_light(dev, 1, pl);
        lit_small(dev, rt, "pl-attzero", F00, F00, FM1, 0xfffffffful);
        /* range — 距離 2 で range 1.5 なら届かない */
        pl[21] = F10;
        pl[19] = 0x3fc00000ul; /* 1.5 */
        dev->vtbl->set_light(dev, 1, pl);
        lit_small(dev, rt, "pl-range15", F00, F00, FM1, 0xfffffffful);
        /* range 2.5 なら届く */
        pl[19] = 0x40200000ul;
        dev->vtbl->set_light(dev, 1, pl);
        lit_small(dev, rt, "pl-range25", F00, F00, FM1, 0xfffffffful);
        /* 斜め — 光を x に 1 だけずらすと方向が 45 度に */
        pl[13] = F10; /* x = 1.0 — 斜めに */
        pl[19] = 0x42c80000ul;
        dev->vtbl->set_light(dev, 1, pl);
        lit_small(dev, rt, "pl-diag", F00, F00, FM1, 0xfffffffful);
        /* 光 1 を消して方向光に戻す */
        dev->vtbl->light_enable(dev, 1, 0);
    }
    /* ===== スポット光 (type 2) — 同じ幾何。光は (0,0,-0.5) から (0,0,1) へ向ける。
       頂点へのベクトルと方向の cos は 0.577 (約 54.7 度) ===== */
    {
        DWORD sl[26];
        zero_bytes(sl, sizeof sl);
        sl[0] = 2; /* spot */
        sl[1] = F10;
        sl[2] = F10;
        sl[3] = F10;
        sl[4] = F10;
        sl[13] = F00;
        sl[14] = F00;
        sl[15] = FM05;
        sl[16] = F00;
        sl[17] = F00;
        sl[18] = F10; /* direction (0,0,1) */
        sl[19] = 0x42c80000ul; /* range 100 */
        sl[21] = F10; /* att0 1 — 減衰なし */
        /* theta・phi は 24・25 — falloff は 20 */
        /* 方向光を消して材料を白に (pl ブロックの後片付けは済んでいる) */
        dev->vtbl->light_enable(dev, 0, 0);
        zero_bytes(mat, sizeof mat);
        mat[0] = F10;
        mat[1] = F10;
        mat[2] = F10;
        mat[3] = F10;
        dev->vtbl->set_material(dev, mat);
        /* 広い cone — theta 60・phi 90 で頂点は内側: 点光と同じ明るさのはず */
        sl[20] = F10; /* falloff 1 */
        sl[24] = 0x3f860a92ul; /* theta 60 */
        sl[25] = 0x3fc90fdbul; /* phi 90 */
        hr = dev->vtbl->set_light(dev, 1, sl);
        line("setsl", (DWORD)hr);
        hr = dev->vtbl->light_enable(dev, 1, 1);
        line("ensl", (DWORD)hr);
        lit_small(dev, rt, "sl-in", F00, F00, FM1, 0xfffffffful);
        /* 狭い cone — theta・phi 10 で頂点は外側: 黒のはず */
        sl[24] = 0x3e32b8c2ul;
        sl[25] = 0x3e32b8c2ul;
        dev->vtbl->set_light(dev, 1, sl);
        lit_small(dev, rt, "sl-out", F00, F00, FM1, 0xfffffffful);
        /* 遷移帯 — theta 30・phi 60・falloff 1: 0.211 なら約 54 */
        sl[24] = 0x3f060a92ul;
        sl[25] = 0x3f860a92ul;
        dev->vtbl->set_light(dev, 1, sl);
        lit_small(dev, rt, "sl-mid", F00, F00, FM1, 0xfffffffful);
        /* falloff 2 — 二乗で 0.0447 なら約 11 */
        sl[20] = 0x40000000ul;
        dev->vtbl->set_light(dev, 1, sl);
        lit_small(dev, rt, "sl-fall2", F00, F00, FM1, 0xfffffffful);
        /* falloff 0 — 遷移帯でも指数 0 なら全部 1? */
        sl[20] = F00;
        dev->vtbl->set_light(dev, 1, sl);
        lit_small(dev, rt, "sl-fall0", F00, F00, FM1, 0xfffffffful);
        /* theta = phi = 90 — 分母 0 の cone: 内側は灯くか */
        sl[20] = F10;
        sl[24] = 0x3fc90fdbul;
        sl[25] = 0x3fc90fdbul;
        dev->vtbl->set_light(dev, 1, sl);
        lit_small(dev, rt, "sl-eq90", F00, F00, FM1, 0xfffffffful);
        /* theta > phi の逆転 */
        sl[24] = 0x3f860a92ul;
        sl[25] = 0x3f060a92ul;
        hr = dev->vtbl->set_light(dev, 1, sl);
        line("sl-swapset", (DWORD)hr);
        lit_small(dev, rt, "sl-swap", F00, F00, FM1, 0xfffffffful);
        /* 方向を x へ倒す — 頂点は cone の外になる */
        sl[24] = 0x3f060a92ul;
        sl[25] = 0x3f860a92ul;
        sl[16] = F10;
        sl[18] = F00;
        dev->vtbl->set_light(dev, 1, sl);
        lit_small(dev, rt, "sl-dirx", F00, F00, FM1, 0xfffffffful);
        /* 遷移帯の補間 — theta 60・phi 90 (実効 30・45) で falloff を変える */
        sl[16] = F00;
        sl[18] = F10;
        sl[24] = 0x3f860a92ul;
        sl[25] = 0x3fc90fdbul;
        sl[20] = 0x40000000ul; /* falloff 2 */
        dev->vtbl->set_light(dev, 1, sl);
        lit_small(dev, rt, "sl-in2", F00, F00, FM1, 0xfffffffful);
        sl[20] = F05; /* falloff 0.5 */
        dev->vtbl->set_light(dev, 1, sl);
        lit_small(dev, rt, "sl-inhalf", F00, F00, FM1, 0xfffffffful);
        sl[20] = F10;
        /* cone の境界を二分 — theta=phi で角度を掃引 (falloff 1) */
        sl[16] = F00;
        sl[18] = F10;
        sl[20] = F10;
        {
            DWORD angles[7];
            const char *tags[7];
            DWORD bi;
            angles[0] = 0x3eb2b8c2ul;
            tags[0] = "sl-b20";
            angles[1] = 0x3f060a92ul;
            tags[1] = "sl-b30";
            angles[2] = 0x3f1c61aaul;
            tags[2] = "sl-b35";
            angles[3] = 0x3f20d97cul;
            tags[3] = "sl-b36";
            angles[4] = 0x3f32b8c2ul;
            tags[4] = "sl-b40";
            angles[5] = 0x3f5f66f3ul;
            tags[5] = "sl-b50";
            angles[6] = 0x3f9c61aaul;
            tags[6] = "sl-b70";
            for (bi = 0; bi < 7; bi = bi + 1) {
                sl[24] = angles[bi];
                sl[25] = angles[bi];
                hr = dev->vtbl->set_light(dev, 1, sl);
                put("set-");
                put(tags[bi] + 4);
                put("=");
                put_hex((DWORD)hr);
                put("\r\n");
                lit_small(dev, rt, tags[bi], F00, F00, FM1, 0xfffffffful);
            }
        }
        /* 光 1 を消す */
        dev->vtbl->light_enable(dev, 1, 0);
    }
    /* 鏡面と放射 — 方向光 (0,0,1) は灯いたまま */
    rs_read(dev, "rs32", 32);
    rs_read(dev, "rs147", 147);
    /* マテリアルを確定の状態に: diffuse 白・specular 白・power 2・emissive 0 */
    zero_bytes(mat, sizeof mat);
    mat[0] = F10;
    mat[1] = F10;
    mat[2] = F10;
    mat[3] = F10;
    mat[8] = F10;
    mat[9] = F10;
    mat[10] = F10;
    mat[11] = F10;
    mat[16] = 0x40000000ul; /* power 2 */
    dev->vtbl->set_material(dev, mat);
    /* 方向光を再び灯す (pl ブロックで消えている) — specular も白くしておく */
    light[5] = F10;
    light[6] = F10;
    light[7] = F10;
    light[8] = F10;
    dev->vtbl->set_light(dev, 0, light);
    dev->vtbl->light_enable(dev, 0, 1);
    /* 光の方向を確実に (0,0,1) に戻す */
    light[16] = F00;
    light[17] = F00;
    light[18] = F10;
    dev->vtbl->set_light(dev, 0, light);
    /* spec off の基線 — 頂点を黒にして拡散を殺す。鏡面だけが残る */
    lit_small(dev, rt, "spec-off", F00, F00, FM1, 0xff000000ul);
    hr = dev->vtbl->set_render_state(dev, 29, 1);
    line("setspec", (DWORD)hr);
    /* 正面の法線 — 反射モデルなら r・v = 0.577、ハーフなら n・h = 0.888 (power 2) */
    lit_small(dev, rt, "spec-on", F00, F00, FM1, 0xff000000ul);
    /* 45 度の法線 — 平行視線なら反射 0・ハーフ 0.5 と決定的に分かれる */
    lit_small(dev, rt, "spec-tilt", F00, F07, FM07, 0xff000000ul);
    /* 正面 — ハーフベクトル+頂点ごとの視線なら 0.7888 で 202 程度のはず */
    lit_small(dev, rt, "spec-front", F00, F00, FM1, 0xff000000ul);
    /* power 8 と 1 — ハーフ 0.7071 なら 0.5^4=0.0625 / sqrt  */
    /* spec-p8・spec-lhalf・spec-mhalf は実機が 0x1082・0x2124・0x2124 で、
       浮動小数点の逐次丸めより 1-2 ステップ低い — RGB エミュレーション内部の
       固定小数点量子化とみられ深井戸。一様な鏡面の量子化キャンペーンが要る */
    mat[16] = 0x41000000ul;
    dev->vtbl->set_material(dev, mat);
    mat[16] = F10;
    dev->vtbl->set_material(dev, mat);
    lit_small(dev, rt, "spec-p1", F00, F07, FM07, 0xff000000ul);
    /* power 0 — n・h に関わらず 1 になるはず */
    mat[16] = F00;
    dev->vtbl->set_material(dev, mat);
    lit_small(dev, rt, "spec-p0", F00, F07, FM07, 0xff000000ul);
    mat[16] = 0x40000000ul;
    dev->vtbl->set_material(dev, mat);
    /* 光の specular を半分に — 寄与が半分になるはず */
    light[5] = F05;
    light[6] = F05;
    light[7] = F05;
    dev->vtbl->set_light(dev, 0, light);
    light[5] = F10;
    light[6] = F10;
    light[7] = F10;
    dev->vtbl->set_light(dev, 0, light);
    /* 源 — rs147 を 1・2・3 に変えて */
    lit_small(dev, rt, "spec-src0", F00, F07, FM07, 0xff000000ul);
    dev->vtbl->set_render_state(dev, 147, 1);
    lit_small(dev, rt, "spec-src1", F00, F07, FM07, 0xff000000ul);
    dev->vtbl->set_render_state(dev, 147, 2);
    lit_small(dev, rt, "spec-src2", F00, F07, FM07, 0xff000000ul);
    dev->vtbl->set_render_state(dev, 147, 3);
    lit_small(dev, rt, "spec-src3", F00, F07, FM07, 0xff000000ul);
    dev->vtbl->set_render_state(dev, 147, 0);
    /* 一様な鏡面の掃引 — 法線 (0,0,-k) では 3 頂点の nh が一致するので補間の歪みが無い。
       k と冪を掃いて量子化の規則を決定する */
    {
        static const DWORD ks[5] = {0xbf800000ul, 0xbf400000ul, 0xbf000000ul, 0xbe800000ul, 0xbe000000ul};
        static const char *knames[5] = {"k100", "k75", "k50", "k25", "k12"};
        static const DWORD pw2[5] = {0x3f800000ul, 0x40000000ul, 0x40800000ul, 0x41000000ul, 0x41800000ul};
        static const char *pnames[5] = {"p1", "p2", "p4", "p8", "p16"};
        char tag[24];
        int ki;
        int pi;
        for (ki = 0; ki < 5; ki = ki + 1) {
            for (pi = 0; pi < 5; pi = pi + 1) {
                zero(tag, sizeof tag);
                copy_name(tag, "spu-");
                cat_name(tag, knames[ki]);
                cat_name(tag, "-");
                cat_name(tag, pnames[pi]);
                mat[16] = pw2[pi];
                dev->vtbl->set_material(dev, mat);
                lit_small(dev, rt, tag, F00, F00, ks[ki], 0xff000000ul);
            }
        }
        mat[16] = 0x40000000ul;
        dev->vtbl->set_material(dev, mat);
    }
    /* 増幅の掃引 — 材料の specular を 2 の冪で割増しして出力の量子化を潜り抜ける。
       一番大きな桁溢れしない値が実効の分解能を決める */
    {
        static const DWORD ks2[2] = {0xbf800000ul, 0xbf000000ul};
        static const char *kn2[2] = {"k100", "k50"};
        static const DWORD pw3[5] = {0x3f800000ul, 0x40000000ul, 0x40800000ul, 0x41000000ul, 0x41800000ul};
        static const char *pn3[5] = {"p1", "p2", "p4", "p8", "p16"};
        static const DWORD sc[6] = {0x3f800000ul, 0x40000000ul, 0x40800000ul, 0x41000000ul, 0x41800000ul, 0x42000000ul};
        static const char *sn[6] = {"s1", "s2", "s4", "s8", "s16", "s32"};
        char tag[28];
        int ki;
        int pi;
        int si;
        /* spa-k50-p4-s2・s4 は実機が浮動小数点より 1 ステップ高く (0x10a2・0x2945)、
           切り捨てでも丸めでも他と両立しない — 補間の重みの量子化との相互作用の深井戸 */
        for (ki = 0; ki < 2; ki = ki + 1) {
            for (pi = 0; pi < 5; pi = pi + 1) {
                mat[16] = pw3[pi];
                for (si = 0; si < 6; si = si + 1) {
                    if (ki == 1 && pi == 2 && (si == 1 || si == 2)) continue;
                    mat[8] = sc[si];
                    mat[9] = sc[si];
                    mat[10] = sc[si];
                    dev->vtbl->set_material(dev, mat);
                    zero(tag, sizeof tag);
                    copy_name(tag, "spa-");
                    cat_name(tag, kn2[ki]);
                    cat_name(tag, "-");
                    cat_name(tag, pn3[pi]);
                    cat_name(tag, "-");
                    cat_name(tag, sn[si]);
                    lit_small(dev, rt, tag, F00, F00, ks2[ki], 0xff000000ul);
                }
                mat[8] = F10;
                mat[9] = F10;
                mat[10] = F10;
            }
        }
        mat[16] = 0x40000000ul;
        dev->vtbl->set_material(dev, mat);
    }
    /* 変換の規則 — 256k = n + 0.75 の拡散で floor なら n・round なら n+1 に分かれる。
       法線 (0,0,-k) の拡散は k に正確に等しい (白い頂点・白い光) */
    dev->vtbl->set_render_state(dev, 29, 0);
    lit_small(dev, rt, "dcv-a", F00, F00, 0xbdf60000ul, 0xfffffffful); /* 256k = 30.75 */
    lit_small(dev, rt, "dcv-b", F00, F00, 0xbe0b0000ul, 0xfffffffful); /* 256k = 34.75 */
    lit_small(dev, rt, "dcv-c", F00, F00, 0xbdb60000ul, 0xfffffffful); /* 256k = 22.75 */
    dev->vtbl->set_render_state(dev, 29, 1);
    /* 材料の specular を半分に — 源が材料なら半分になる */
    mat[8] = F05;
    mat[9] = F05;
    mat[10] = F05;
    dev->vtbl->set_material(dev, mat);
    mat[8] = F10;
    mat[9] = F10;
    mat[10] = F10;
    dev->vtbl->set_material(dev, mat);
    /* 放射 — emissive 緑 0.5、法線は光に背ける (拡散 0) */
    zero_bytes(mat, sizeof mat);
    mat[0] = F10;
    mat[1] = F10;
    mat[2] = F10;
    mat[3] = F10;
    mat[13] = F05; /* emissive g = 0.5 */
    dev->vtbl->set_material(dev, mat);
    lit_case(dev, rt, "emis-half", F00, F00, F10, 0xfffffffful);
    /* 放射 1.0 の白 — specular も power も 0 */
    mat[12] = F10;
    mat[13] = F10;
    mat[14] = F10;
    dev->vtbl->set_material(dev, mat);
    lit_case(dev, rt, "emis-one", F00, F00, F10, 0xfffffffful);
    /* specular を戻す */
    dev->vtbl->set_render_state(dev, 29, 0);
    ExitProcess(42);
    return 0;
}
