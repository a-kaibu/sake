/*
 * Direct3D 7 の状態ブロック: Begin/End・Create/Apply/Capture/Delete の規則を測る。
 * トークンの並び・録られる状態・エラーを、レンダーステートの往復で確かめる。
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
    HRESULT(WINAPI *get_render_state)(DEV *self, DWORD state, DWORD *out);
    HRESULT(WINAPI *begin_state_block)(DEV *self);
    HRESULT(WINAPI *end_state_block)(DEV *self, DWORD *out);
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
    void *get_texture;
    void *set_texture;
    void *get_texture_stage_state;
    void *set_texture_stage_state;
    void *validate_device;
    HRESULT(WINAPI *apply_state_block)(DEV *self, DWORD token);
    HRESULT(WINAPI *capture_state_block)(DEV *self, DWORD token);
    HRESULT(WINAPI *delete_state_block)(DEV *self, DWORD token);
    HRESULT(WINAPI *create_state_block)(DEV *self, DWORD type, DWORD *out);
    void *load;
    void *light_enable;
    void *get_light_enable;
    void *set_clip_plane;
    void *get_clip_plane;
};

struct DEV {
    DEVV *vtbl;
};

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

/* 環境光のレンダーステート (139) — 既定は 0 */
#define RS_AMBIENT 139

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

static void put_rs(DEV *dev, const char *tag, DWORD state) {
    DWORD value;
    HRESULT hr;
    value = 0xdeadbeef;
    hr = dev->vtbl->get_render_state(dev, state, &value);
    put(tag);
    put("=");
    put_hex((DWORD)hr);
    put(" v=");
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
    DWORD token;
    DWORD token2;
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
    /* 往復の確認 — 139 は書いて読める */
    line("rs-set", (DWORD)dev->vtbl->set_render_state(dev, RS_AMBIENT, 0x11223344));
    put_rs(dev, "rs-round", RS_AMBIENT);
    line("rs-back", (DWORD)dev->vtbl->set_render_state(dev, RS_AMBIENT, 0));
    /* end だけ — begin 無し */
    token = 0xdead;
    line("sb-end0", (DWORD)dev->vtbl->end_state_block(dev, &token));
    line("sb-end0-t", token);
    /* 基本 — begin/end でトークン */
    line("sb-begin", (DWORD)dev->vtbl->begin_state_block(dev));
    token = 0xdead;
    line("sb-end", (DWORD)dev->vtbl->end_state_block(dev, &token));
    line("sb-token1", token);
    /* 2個目のトークン */
    line("sb-begin2", (DWORD)dev->vtbl->begin_state_block(dev));
    token2 = 0xdead;
    line("sb-end2", (DWORD)dev->vtbl->end_state_block(dev, &token2));
    line("sb-token2", token2);
    /* 二重の begin */
    line("sb-b3", (DWORD)dev->vtbl->begin_state_block(dev));
    line("sb-double", (DWORD)dev->vtbl->begin_state_block(dev));
    token = 0xdead;
    line("sb-end3", (DWORD)dev->vtbl->end_state_block(dev, &token));
    line("sb-token3", token);
    /* 録画の間の状態は装置に効くか — begin・set・end の直後に読む */
    line("sb-b4", (DWORD)dev->vtbl->begin_state_block(dev));
    line("sb-recset", (DWORD)dev->vtbl->set_render_state(dev, RS_AMBIENT, 0x00abcdef));
    put_rs(dev, "sb-mid", RS_AMBIENT);
    token = 0xdead;
    line("sb-end4", (DWORD)dev->vtbl->end_state_block(dev, &token));
    line("sb-token4", token);
    put_rs(dev, "sb-live", RS_AMBIENT);
    /* apply — 0 に戻してから適用すると録画の値に戻るか */
    line("rs-zero", (DWORD)dev->vtbl->set_render_state(dev, RS_AMBIENT, 0));
    line("sb-apply", (DWORD)dev->vtbl->apply_state_block(dev, token));
    put_rs(dev, "sb-applied", RS_AMBIENT);
    /* 録画に無い状態は apply で変わらないか — 140 はブロックに無い */
    line("rs-140", (DWORD)dev->vtbl->set_render_state(dev, 140, 3));
    line("sb-apply2", (DWORD)dev->vtbl->apply_state_block(dev, token));
    put_rs(dev, "sb-unrec", 140);
    /* create — type 1 (ALL)・2 (PIXEL)・3 (VERTEX)・0 */
    line("sb-c1", (DWORD)dev->vtbl->create_state_block(dev, 1, &token));
    line("sb-ct1", token);
    line("sb-c2", (DWORD)dev->vtbl->create_state_block(dev, 2, &token2));
    line("sb-ct2", token2);
    line("sb-c3", (DWORD)dev->vtbl->create_state_block(dev, 3, &token));
    line("sb-ct3", token);
    line("sb-c0", (DWORD)dev->vtbl->create_state_block(dev, 0, &token));
    line("sb-c4", (DWORD)dev->vtbl->create_state_block(dev, 4, &token));
    /* capture — 今の状態を 1 のブロックに捕らえて、変えてから apply で戻るか */
    line("rs-cap", (DWORD)dev->vtbl->set_render_state(dev, RS_AMBIENT, 0x00556677));
    line("sb-capture", (DWORD)dev->vtbl->capture_state_block(dev, token2));
    line("rs-off", (DWORD)dev->vtbl->set_render_state(dev, RS_AMBIENT, 0));
    line("sb-applycap", (DWORD)dev->vtbl->apply_state_block(dev, token2));
    put_rs(dev, "sb-capres", RS_AMBIENT);
    /* capture を VERTEX のブロックに — token は 7 (type 3) */
    line("rs-capv", (DWORD)dev->vtbl->set_render_state(dev, RS_AMBIENT, 0x00556677));
    line("sb-capv", (DWORD)dev->vtbl->capture_state_block(dev, 7));
    line("rs-offv", (DWORD)dev->vtbl->set_render_state(dev, RS_AMBIENT, 0));
    line("sb-applyv", (DWORD)dev->vtbl->apply_state_block(dev, 7));
    put_rs(dev, "sb-capvres", RS_AMBIENT);
    /* capture を ALL のブロックに — token は 5 (type 1) */
    line("rs-cap1", (DWORD)dev->vtbl->set_render_state(dev, RS_AMBIENT, 0x00556677));
    token = 5;
    line("sb-capall", (DWORD)dev->vtbl->capture_state_block(dev, token));
    line("rs-off1", (DWORD)dev->vtbl->set_render_state(dev, RS_AMBIENT, 0));
    line("sb-applyall", (DWORD)dev->vtbl->apply_state_block(dev, token));
    put_rs(dev, "sb-capallres", RS_AMBIENT);
    /* delete しても apply が効くか — 消す前のブロックの値を読む */
    line("sb-del", (DWORD)dev->vtbl->delete_state_block(dev, token));
    line("rs-off2", (DWORD)dev->vtbl->set_render_state(dev, RS_AMBIENT, 0x00111111));
    line("sb-delapp2", (DWORD)dev->vtbl->apply_state_block(dev, token));
    put_rs(dev, "sb-delval", RS_AMBIENT);
    /* delete — 消したトークンの apply */
    line("sb-del", (DWORD)dev->vtbl->delete_state_block(dev, token2));
    line("sb-delapply", (DWORD)dev->vtbl->apply_state_block(dev, token2));
    line("sb-del2", (DWORD)dev->vtbl->delete_state_block(dev, token2));
    /* 不正なトークンの apply は実機でクラッシュする (測定済み — プローブには残せない) */
    (void)rt;
    ExitProcess(42);
    return 42;
}
