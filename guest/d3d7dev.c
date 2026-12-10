/*
 * Direct3D 7 の装置の作成 (D3D2): DirectDrawCreateEx で DirectDraw7、QueryInterface で IDirect3D7。
 * 3DDEVICE の caps のあるオフスクリーンの面を作り、CreateDevice で RGB Emulation・HAL・T&L HAL の
 * 装置を作る。装置のレンダーステートの既定値 (0 から 255) と、書き込みの往復、間違った GUID や
 * 3DDEVICE の無い面での作成の結果を書く。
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
    METHOD(create_vertex_buffer, D7 *self, void *desc, void **vb, DWORD flags);
    METHOD(enum_zbuffer_formats, D7 *self, const GUID *guid, void *cb, void *ctx);
    METHOD(evict_managed_textures, D7 *self);
};

struct D7 {
    D7V *vtbl;
};

/* IDirect3DDevice7 — SetRenderState (20) と GetRenderState (21) までの位置だけ合わせる。 */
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
};

struct DEV {
    DEVV *vtbl;
};

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID GUID_HAL = {0x84e63de0, 0x46aa, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}};
static const GUID GUID_TNL = {0xf5049e78, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_BAD = {0x11111111, 0x2222, 0x3333, {0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb}};

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

static void make_rt_desc(DDSURFACEDESC2 *d, int with3d) {
    zero_bytes(d, sizeof *d);
    d->size = sizeof *d;
    d->flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d->width = 8;
    d->height = 4;
    d->format.size = sizeof d->format;
    d->format.flags = DDPF_RGB;
    d->format.bit_count = 16;
    d->format.red_mask = 0xf800;
    d->format.green_mask = 0x7e0;
    d->format.blue_mask = 0x1f;
    d->caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY | (with3d ? DDSCAPS_3DDEVICE : 0);
}

static void get_states(DEV *dev, const char *tag) {
    DWORD st;
    for (st = 0; st < 256; st++) {
        DWORD v = 0xdeadbeef;
        HRESULT hr = dev->vtbl->get_render_state(dev, st, &v);
        put(tag);
        put(" rs");
        put_hex(st);
        if (hr) {
            put(" hr ");
            put_hex((DWORD)hr);
        } else {
            put(" = ");
            put_hex(v);
        }
        put("\r\n");
    }
}

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
    SURFACE *rt;
    SURFACE *plain;
    DEV *dev;
    DDSURFACEDESC2 desc;
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    m = LoadLibraryA("ddraw.dll");
    line("load", (DWORD)(size_t)m != 0);
    createex = (void *)GetProcAddress(m, "DirectDrawCreateEx");
    line("proc", (DWORD)(size_t)createex != 0);
    dd7 = NULL;
    hr = createex(NULL, (void **)&dd7, &IID_DD7, NULL);
    line("createex", (DWORD)hr);
    if (hr == 0) {
        /* 協調レベルの前に面を作ろうとすると失敗するはず */
        rt = NULL;
        make_rt_desc(&desc, 1);
        hr = dd7->vtbl->create_surface(dd7, &desc, &rt, NULL);
        line("surface-nocoop", (DWORD)hr);
        line("coop", (DWORD)dd7->vtbl->set_cooperative_level(dd7, NULL, 8));
        d7 = NULL;
        hr = dd7->vtbl->query_interface(dd7, &IID_D3D7, (void **)&d7);
        line("qi", (DWORD)hr);
        if (hr == 0) {
            /* 3DDEVICE のある面で RGB の装置を作る */
            rt = NULL;
            hr = dd7->vtbl->create_surface(dd7, &desc, &rt, NULL);
            line("surface", (DWORD)hr);
            if (hr == 0) {
                dev = NULL;
                hr = d7->vtbl->create_device(d7, &GUID_RGB, rt, &dev);
                line("dev-rgb", (DWORD)hr);
                if (hr == 0) {
                    DWORD v;
                    get_states(dev, "rgb");
                    /* 書き込みの往復: いくつかのステートに書いて読む */
                    hr = dev->vtbl->set_render_state(dev, 22, 1);
                    line("set22-1", (DWORD)hr);
                    v = 0xdead;
                    hr = dev->vtbl->get_render_state(dev, 22, &v);
                    line("get22", (DWORD)hr);
                    line("v22", v);
                    hr = dev->vtbl->set_render_state(dev, 22, 3);
                    line("set22-3", (DWORD)hr);
                    v = 0xdead;
                    dev->vtbl->get_render_state(dev, 22, &v);
                    line("v22back", v);
                    /* 無効なステートへの書き込み */
                    hr = dev->vtbl->set_render_state(dev, 1, 0);
                    line("set1", (DWORD)hr);
                    hr = dev->vtbl->set_render_state(dev, 999, 0);
                    line("set999", (DWORD)hr);
                    hr = dev->vtbl->get_render_state(dev, 999, &v);
                    line("get999", (DWORD)hr);
                    /* 参照の数 */
                    line("dev-addref", dev->vtbl->add_ref(dev));
                    line("dev-release", dev->vtbl->release(dev));
                    line("dev-final-release", dev->vtbl->release(dev));
                }
                /* 作り直して HAL と T&L を試す */
                dev = NULL;
                hr = d7->vtbl->create_device(d7, &GUID_HAL, rt, &dev);
                line("dev-hal", (DWORD)hr);
                if (hr == 0) {
                    DWORD v = 0xdead;
                    hr = dev->vtbl->get_render_state(dev, 22, &v);
                    line("hal22-hr", (DWORD)hr);
                    line("hal22", v);
                    dev->vtbl->release(dev);
                }
                dev = NULL;
                hr = d7->vtbl->create_device(d7, &GUID_TNL, rt, &dev);
                line("dev-tnl", (DWORD)hr);
                if (hr == 0) {
                    dev->vtbl->release(dev);
                }
                /* 間違った GUID */
                dev = NULL;
                hr = d7->vtbl->create_device(d7, &GUID_BAD, rt, &dev);
                line("dev-badguid", (DWORD)hr);
                line("dev-badnull", (DWORD)(size_t)dev == 0);
                rt->vtbl->release(rt);
            }
            /* IDirect3D7 自身の参照の数と問い合わせ */
            line("d7-addref", d7->vtbl->add_ref(d7));
            line("d7-release", d7->vtbl->release(d7));
            {
                D7 *again = NULL;
                hr = d7->vtbl->query_interface(d7, &IID_D3D7, (void **)&again);
                line("d7-qi-self", (DWORD)hr);
                line("d7-qi-same", (DWORD)(size_t)again == (DWORD)(size_t)d7);
                if (hr == 0) {
                    line("d7-qi-release", again->vtbl->release(again));
                }
            }
            /* 3DDEVICE の無い面では */
            plain = NULL;
            make_rt_desc(&desc, 0);
            hr = dd7->vtbl->create_surface(dd7, &desc, &plain, NULL);
            line("surface-plain", (DWORD)hr);
            if (hr == 0) {
                dev = NULL;
                hr = d7->vtbl->create_device(d7, &GUID_RGB, plain, &dev);
                line("dev-plain", (DWORD)hr);
                if (hr == 0) {
                    dev->vtbl->release(dev);
                }
                plain->vtbl->release(plain);
            }
        }
    }
    return 42;
}
