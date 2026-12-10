/*
 * Direct3D 7 のビューポートと変換 (D3D2): SetViewport/GetViewport・
 * SetTransform/GetTransform の往復と検査を測る。既定のビューポート、
 * NULL・範囲外のビューポート、未知の行列の種類も書く。
 *
 * 出力には実行のたびに変わる値 (アドレス) を含めない。
 * (NULL の行列は実機でクラッシュするので測らない。)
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
    HRESULT(WINAPI *set_transform)(DEV *self, DWORD state, void *matrix);
    HRESULT(WINAPI *get_transform)(DEV *self, DWORD state, void *matrix);
    HRESULT(WINAPI *set_viewport)(DEV *self, void *viewport);
    void *multiply_transform;
    HRESULT(WINAPI *get_viewport)(DEV *self, void *viewport);
};

struct DEV {
    DEVV *vtbl;
};

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

static void put_matrix(const char *tag, DWORD *m) {
    DWORD i;
    put(tag);
    for (i = 0; i < 16; i++) {
        put(" ");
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
    DWORD vp[8];
    DWORD mat[16];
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
    desc.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    desc.width = 8;
    desc.height = 4;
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
    /* 既定のビューポート (面いっぱい) */
    for (i = 0; i < 8; i++) vp[i] = 0xdeadbeef;
    hr = dev->vtbl->get_viewport(dev, vp);
    line("getvp-default", (DWORD)hr);
    put("vp");
    for (i = 0; i < 8; i++) {
        put(" ");
        put_hex(vp[i]);
    }
    put("\r\n");
    /* ビューポートを書いて読む — x・y・w・h・minz・maxz の 6 フィールド */
    zero_bytes(vp, sizeof vp);
    vp[0] = 2;    /* x */
    vp[1] = 1;    /* y */
    vp[2] = 4;    /* width */
    vp[3] = 3;    /* height */
    vp[4] = 0;            /* minz = 0.0 */
    vp[5] = 0x3f800000;   /* maxz = 1.0 */
    hr = dev->vtbl->set_viewport(dev, vp);
    line("setvp", (DWORD)hr);
    for (i = 0; i < 8; i++) vp[i] = 0xdead;
    hr = dev->vtbl->get_viewport(dev, vp);
    line("getvp", (DWORD)hr);
    put("vp2");
    for (i = 0; i < 8; i++) {
        put(" ");
        put_hex(vp[i]);
    }
    put("\r\n");
    /* NULL と範囲の外 */
    hr = dev->vtbl->set_viewport(dev, NULL);
    line("setvp-null", (DWORD)hr);
    zero_bytes(vp, sizeof vp);
    vp[0] = 9;    /* x が面の幅 8 を越える */
    vp[1] = 0;
    vp[2] = 4;
    vp[3] = 4;
    vp[5] = 0x3f800000;
    hr = dev->vtbl->set_viewport(dev, vp);
    line("setvp-outside", (DWORD)hr);
    zero_bytes(vp, sizeof vp);
    vp[0] = 0;
    vp[1] = 0;
    vp[2] = 0;    /* 幅 0 */
    vp[3] = 0;
    vp[5] = 0x3f800000;
    hr = dev->vtbl->set_viewport(dev, vp);
    line("setvp-zero", (DWORD)hr);
    zero_bytes(vp, sizeof vp);
    vp[0] = 6;
    vp[1] = 2;
    vp[2] = 4;    /* x + w = 10 > 8 にはみ出す */
    vp[3] = 4;
    vp[5] = 0x3f800000;
    hr = dev->vtbl->set_viewport(dev, vp);
    line("setvp-overflow", (DWORD)hr);
    zero_bytes(vp, sizeof vp);
    vp[0] = 6;
    vp[1] = 2;
    vp[2] = 2;
    vp[3] = 2;
    vp[5] = 0x3f800000;
    hr = dev->vtbl->set_viewport(dev, vp);
    line("setvp-partial", (DWORD)hr);
    /* 変換 — 既定の行列 */
    for (i = 0; i < 16; i++) mat[i] = 0xdeadbeef;
    hr = dev->vtbl->get_transform(dev, 1, mat);
    line("gettr-world-default", (DWORD)hr);
    put_matrix("world", mat);
    for (i = 0; i < 16; i++) mat[i] = 0xdeadbeef;
    hr = dev->vtbl->get_transform(dev, 2, mat);
    line("gettr-view-default", (DWORD)hr);
    put_matrix("view", mat);
    for (i = 0; i < 16; i++) mat[i] = 0xdeadbeef;
    hr = dev->vtbl->get_transform(dev, 3, mat);
    line("gettr-proj-default", (DWORD)hr);
    put_matrix("projdef", mat);
    /* 単位でない行列を書いて読む */
    for (i = 0; i < 16; i++) mat[i] = 0x3f000000 + i;
    mat[0] = 0x40000000;
    mat[5] = 0x3f800000;
    mat[10] = 0x3f800000;
    mat[15] = 0x3f800000;
    hr = dev->vtbl->set_transform(dev, 1, mat);
    line("settr-world", (DWORD)hr);
    for (i = 0; i < 16; i++) mat[i] = 0xdead;
    hr = dev->vtbl->get_transform(dev, 1, mat);
    line("gettr-world", (DWORD)hr);
    put_matrix("world2", mat);
    /* 未知の種類 — 書いた 99 は読めるか */
    hr = dev->vtbl->set_transform(dev, 99, mat);
    line("settr-99", (DWORD)hr);
    for (i = 0; i < 16; i++) mat[i] = 0xdead;
    hr = dev->vtbl->get_transform(dev, 99, mat);
    line("gettr-99", (DWORD)hr);
    put_matrix("m99", mat);
    hr = dev->vtbl->set_transform(dev, 0, mat);
    line("settr-0", (DWORD)hr);
    hr = dev->vtbl->get_transform(dev, 0, mat);
    line("gettr-0", (DWORD)hr);
    hr = dev->vtbl->set_transform(dev, 256, mat);
    line("settr-256", (DWORD)hr);
    hr = dev->vtbl->get_transform(dev, 256, mat);
    line("gettr-256", (DWORD)hr);
    hr = dev->vtbl->set_transform(dev, 4, mat);
    line("settr-4", (DWORD)hr);
    hr = dev->vtbl->get_transform(dev, 4, mat);
    line("gettr-4", (DWORD)hr);
    ExitProcess(42);
    return 0;
}
