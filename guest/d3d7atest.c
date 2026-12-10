/*
 * Direct3D 7 のアルファテスト (D3D2): ALPHATESTENABLE (15)・ALPHAREF (24)・ALPHAFUNC (25) の
 * 比較の規則を測る。アルファの違う三角形を描き、灯るか灯らないかで判定を確かめる。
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
    HRESULT(WINAPI *get_render_state)(DEV *self, DWORD state, DWORD *value);
    void *begin_state_block;
    void *end_state_block;
    void *pre_load;
    HRESULT(WINAPI *draw_primitive)(DEV *self, DWORD primtype, DWORD fvf, void *vertices, DWORD count, DWORD flags);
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
#define D3DFVF_TLVERTEX 0x1c4

#define D3DRS_ALPHATESTENABLE 15
#define D3DRS_ALPHAREF 24
#define D3DRS_ALPHAFUNC 25

#define D3DCMP_NEVER 1
#define D3DCMP_LESS 2
#define D3DCMP_EQUAL 3
#define D3DCMP_LESSEQUAL 4
#define D3DCMP_GREATER 5
#define D3DCMP_NOTEQUAL 6
#define D3DCMP_GREATEREQUAL 7
#define D3DCMP_ALWAYS 8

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

/* 面の中央の画素を読む — 灯れば 0 でない */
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

/* アルファ alpha の三角形を比較 func・参照 ref で描き、中央の画素を報告する */
static void atest_case(DEV *dev, SURFACE *rt, const char *tag, DWORD alpha, DWORD func, DWORD ref) {
    D3DRECT all = {0, 0, 8, 8};
    TLV v[3];
    DWORD got;
    DWORD color;
    dev->vtbl->set_render_state(dev, D3DRS_ALPHATESTENABLE, 1);
    dev->vtbl->set_render_state(dev, D3DRS_ALPHAFUNC, func);
    dev->vtbl->set_render_state(dev, D3DRS_ALPHAREF, ref);
    dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
    color = (alpha << 24) | 0x00ff0000;
    v[0] = vert(F05, F05, color);
    v[1] = vert(F70, F05, color);
    v[2] = vert(F05, F70, color);
    dev->vtbl->begin_scene(dev);
    dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, v, 3, 0);
    dev->vtbl->end_scene(dev);
    got = peek(rt);
    put(tag);
    put("=");
    put_hex(got);
    put("\r\n");
    dev->vtbl->set_render_state(dev, D3DRS_ALPHATESTENABLE, 0);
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
    DWORD value = 0xaa;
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
    /* 既定値 */
    hr = dev->vtbl->get_render_state(dev, D3DRS_ALPHATESTENABLE, &value);
    line("atest15-default", value);
    hr = dev->vtbl->get_render_state(dev, D3DRS_ALPHAREF, &value);
    line("alpharef-default", value);
    hr = dev->vtbl->get_render_state(dev, D3DRS_ALPHAFUNC, &value);
    line("alphafunc-default", value);
    /* 比較の網羅: アルファ 128・参照 128 で各 func */
    atest_case(dev, rt, "never128", 128, D3DCMP_NEVER, 128);
    atest_case(dev, rt, "less128-eq", 128, D3DCMP_LESS, 128);
    atest_case(dev, rt, "less127", 127, D3DCMP_LESS, 128);
    atest_case(dev, rt, "equal128", 128, D3DCMP_EQUAL, 128);
    atest_case(dev, rt, "equal127", 127, D3DCMP_EQUAL, 128);
    atest_case(dev, rt, "lesseq128", 128, D3DCMP_LESSEQUAL, 128);
    atest_case(dev, rt, "greater128-eq", 128, D3DCMP_GREATER, 128);
    atest_case(dev, rt, "greater129", 129, D3DCMP_GREATER, 128);
    atest_case(dev, rt, "notequal128", 128, D3DCMP_NOTEQUAL, 128);
    atest_case(dev, rt, "notequal127", 127, D3DCMP_NOTEQUAL, 128);
    atest_case(dev, rt, "greatereq128", 128, D3DCMP_GREATEREQUAL, 128);
    atest_case(dev, rt, "always0", 0, D3DCMP_ALWAYS, 128);
    /* 参照 0 でアルファ 0 — EQUAL の特殊な形 */
    atest_case(dev, rt, "eq0ref0", 0, D3DCMP_EQUAL, 0);
    /* 無効のときはアルファ 0 でも描く */
    {
        D3DRECT all = {0, 0, 8, 8};
        TLV v[3];
        dev->vtbl->clear(dev, 1, &all, D3DCLEAR_TARGET, 0, 0, 0);
        v[0] = vert(F05, F05, 0x00ff0000);
        v[1] = vert(F70, F05, 0x00ff0000);
        v[2] = vert(F05, F70, 0x00ff0000);
        dev->vtbl->begin_scene(dev);
        dev->vtbl->draw_primitive(dev, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX, v, 3, 0);
        dev->vtbl->end_scene(dev);
        put("disabled0=");
        put_hex(peek(rt));
        put("\r\n");
    }
    /* 参照の大きな値 — 256 以上はどう扱われるか */
    atest_case(dev, rt, "ref256", 255, D3DCMP_GREATEREQUAL, 256);
    atest_case(dev, rt, "ref255ge", 255, D3DCMP_GREATEREQUAL, 255);
    ExitProcess(42);
    return 0;
}
