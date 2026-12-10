/*
 * Direct3D 7 の MultiplyTransform (D3D2): 行列の積のビットを測る。
 * 分数のある行列で、積の順序 (左×右か右×左か) と IEEE の丸めを確かめる。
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
    void *begin_scene;
    void *end_scene;
    void *get_direct3d;
    void *set_render_target;
    void *get_render_target;
    void *clear;
    HRESULT(WINAPI *set_transform)(DEV *self, DWORD kind, void *matrix);
    HRESULT(WINAPI *get_transform)(DEV *self, DWORD kind, void *matrix);
    void *set_viewport;
    HRESULT(WINAPI *multiply_transform)(DEV *self, DWORD kind, void *matrix);
};

struct DEV {
    DEVV *vtbl;
};

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

#define D3DTS_WORLD 1
#define D3DTS_VIEW 2
#define D3DTS_PROJECTION 3

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

/* 行列の 16 のビットを出す */
static void put_matrix(const char *tag, DWORD *m) {
    int i;
    put(tag);
    for (i = 0; i < 16; i++) {
        put("-");
        put_hex(m[i]);
    }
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
    /* 行列 A: 対角が 2・3・4・5、他は 0 — スケール */
    DWORD ma[16];
    /* 行列 B: ややこしい分数 — 0.1・1/3・回転っぽい値 */
    DWORD mb[16];
    DWORD om[16];
    int i;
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
    /* 行列 A: 非対角の分数 — 加算の丸めが効くように散らす。
       0.6=0x3f19999a 0.8=0x3f4ccccd 0.1=0x3dcccccd 1/3=0x3eaaaaab */
    for (i = 0; i < 16; i++) ma[i] = 0;
    ma[0] = 0x3f19999aul;   /* 0.6 */
    ma[1] = 0x3f4ccccdul;   /* 0.8 */
    ma[2] = 0x3dcccccdul;   /* 0.1 */
    ma[3] = 0x3eaaaaabul;   /* 1/3 */
    ma[4] = 0x3f4ccccdul;
    ma[5] = 0x3f19999aul;
    ma[6] = 0x3eaaaaabul;
    ma[7] = 0x3dcccccdul;
    ma[8] = 0x3dcccccdul;
    ma[9] = 0x3eaaaaabul;
    ma[10] = 0x3f19999aul;
    ma[11] = 0x3f4ccccdul;
    ma[12] = 0x3eaaaaabul;
    ma[13] = 0x3dcccccdul;
    ma[14] = 0x3f4ccccdul;
    ma[15] = 0x3f19999aul;
    /* 行列 B: 0.1=0x3dcccccd, 1/3=0x3eaaaaab, 0.5=0x3f000000, 1.0=0x3f800000 を散らす */
    for (i = 0; i < 16; i++) mb[i] = 0;
    mb[0] = 0x3dcccccdul;  /* 0.1 */
    mb[1] = 0x3eaaaaabul;  /* 1/3 */
    mb[2] = 0x3f000000ul;  /* 0.5 */
    mb[3] = 0x3f800000ul;  /* 1.0 */
    mb[4] = 0x3eaaaaabul;
    mb[5] = 0x3dcccccdul;
    mb[6] = 0x3f800000ul;
    mb[7] = 0x3f000000ul;
    mb[8] = 0x3f000000ul;
    mb[9] = 0x3f800000ul;
    mb[10] = 0x3dcccccdul;
    mb[11] = 0x3eaaaaabul;
    mb[12] = 0x3f800000ul;
    mb[13] = 0x3f000000ul;
    mb[14] = 0x3eaaaaabul;
    mb[15] = 0x3dcccccdul;
    /* WORLD = A としてから B を掛ける — 積の順序が分かるように非対称に */
    hr = dev->vtbl->set_transform(dev, D3DTS_WORLD, ma);
    line("set-world", (DWORD)hr);
    hr = dev->vtbl->multiply_transform(dev, D3DTS_WORLD, mb);
    line("mult-world", (DWORD)hr);
    zero_bytes(om, sizeof om);
    hr = dev->vtbl->get_transform(dev, D3DTS_WORLD, om);
    line("get-world", (DWORD)hr);
    put_matrix("world", om);
    /* 同じことを VIEW で — 種類による違いは無いはず */
    hr = dev->vtbl->set_transform(dev, D3DTS_VIEW, ma);
    line("set-view", (DWORD)hr);
    hr = dev->vtbl->multiply_transform(dev, D3DTS_VIEW, mb);
    line("mult-view", (DWORD)hr);
    zero_bytes(om, sizeof om);
    hr = dev->vtbl->get_transform(dev, D3DTS_VIEW, om);
    put_matrix("view", om);
    /* 種類 0 と 99 — 範囲外はどう返すか */
    hr = dev->vtbl->multiply_transform(dev, 0, mb);
    line("mult-kind0", (DWORD)hr);
    hr = dev->vtbl->multiply_transform(dev, 99, mb);
    line("mult-kind99", (DWORD)hr);
    /* 単位行列との積は元のままか — 丸めの素性を確かめる */
    {
        DWORD ident[16];
        for (i = 0; i < 16; i++) ident[i] = 0;
        ident[0] = ident[5] = ident[10] = ident[15] = 0x3f800000ul;
        hr = dev->vtbl->set_transform(dev, D3DTS_PROJECTION, mb);
        line("set-proj", (DWORD)hr);
        hr = dev->vtbl->multiply_transform(dev, D3DTS_PROJECTION, ident);
        line("mult-ident", (DWORD)hr);
        zero_bytes(om, sizeof om);
        hr = dev->vtbl->get_transform(dev, D3DTS_PROJECTION, om);
        put_matrix("projident", om);
    }
    /* 逆の順序: 単位を先に置いて B を掛ける — 同じく元のままか */
    {
        DWORD ident[16];
        for (i = 0; i < 16; i++) ident[i] = 0;
        ident[0] = ident[5] = ident[10] = ident[15] = 0x3f800000ul;
        hr = dev->vtbl->set_transform(dev, D3DTS_PROJECTION, ident);
        line("set-proj2", (DWORD)hr);
        hr = dev->vtbl->multiply_transform(dev, D3DTS_PROJECTION, mb);
        line("mult-b", (DWORD)hr);
        zero_bytes(om, sizeof om);
        hr = dev->vtbl->get_transform(dev, D3DTS_PROJECTION, om);
        put_matrix("projb", om);
    }
    ExitProcess(42);
    return 0;
}
