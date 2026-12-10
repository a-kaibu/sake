/*
 * Direct3D 7 の ComputeSphereVisibility: 球と視錐台の判定の規則を測る。
 * 恒等変換では錐台は x,y が [-1,1]・z が [0,1]。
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
    void *begin_scene;
    void *end_scene;
    void *get_direct3d;
    void *set_render_target;
    void *get_render_target;
    void *clear;
    HRESULT(WINAPI *set_transform)(DEV *self, DWORD state, void *matrix);
    void *get_transform;
    void *set_viewport;
    void *multiply_transform;
    void *get_viewport;
    void *set_material;
    void *get_material;
    void *set_light;
    void *get_light;
    void *set_render_state;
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
    HRESULT(WINAPI *compute_sphere_visibility)(DEV *self, void *centers, void *radii, DWORD count, DWORD flags, DWORD *out);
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

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

#define F00 0x00000000ul
#define F10 0x3f800000ul
#define F05 0x3f000000ul
#define F095 0x3f733333ul /* 0.95 */
#define F105 0x3f866666ul /* 1.05 */
#define F20 0x40000000ul
#define F30 0x40400000ul
#define FM105 0xbf866666ul /* -1.05 */
#define FM1 0xbf800000ul
#define FM3 0xc0400000ul
#define F01 0x3dcccccdul /* 0.1 */
#define F005 0x3d4ccccdul /* 0.05 */
#define F33 0x40555555ul /* 3.33 */

typedef struct {
    DWORD x;
    DWORD y;
    DWORD z;
} VEC;

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

/* 球ひとつを測る — 中心と半径は浮動小数点ビット */
static void csv_case(DEV *dev, const char *tag, DWORD cx, DWORD cy, DWORD cz, DWORD radius) {
    VEC centers[1];
    DWORD radii[1];
    DWORD outv[2];
    HRESULT hr;
    centers[0].x = cx;
    centers[0].y = cy;
    centers[0].z = cz;
    radii[0] = radius;
    outv[0] = 0xdeadbeef;
    hr = dev->vtbl->compute_sphere_visibility(dev, centers, radii, 1, 0, outv);
    put(tag);
    put("=");
    put_hex((DWORD)hr);
    put("-bits");
    put_hex(outv[0]);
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
    DWORD zero16[16] = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    DWORD move[16] = {F10, 0, 0, 0, 0, F10, 0, 0, 0, 0, F10, 0, F30, 0, 0, F10};
    VEC centers[3];
    DWORD radii[3];
    DWORD out3[4];
    DWORD one_radius[1];
    DWORD one_out[2];
    VEC one_center[1];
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
    dev->vtbl->set_transform(dev, 1, ident);
    dev->vtbl->set_transform(dev, 2, ident);
    dev->vtbl->set_transform(dev, 3, ident);

    /* 完全に内側 — (0,0,0.5) 半径 0.1 */
    csv_case(dev, "in", F00, F00, F05, F01);
    /* 右 — x=3 は外、x=1.05 は交差 */
    csv_case(dev, "out-r", F30, F00, F05, F01);
    csv_case(dev, "xsect-r", F105, F00, F05, F01);
    /* 左 — x=-3 は外、x=-1.05 は交差 */
    csv_case(dev, "out-l", FM3, F00, F05, F01);
    csv_case(dev, "xsect-l", FM105, F00, F05, F01);
    /* 上 — y=3 / y=1.05 */
    csv_case(dev, "out-t", F00, F30, F05, F01);
    csv_case(dev, "xsect-t", F00, F105, F05, F01);
    /* 下 — y=-3 / y=-1.05 */
    csv_case(dev, "out-b", F00, FM3, F05, F01);
    csv_case(dev, "xsect-b", F00, FM105, F05, F01);
    /* 手前 — z=-1 は外、z=0.05 は交差 */
    csv_case(dev, "out-n", F00, F00, FM1, F01);
    csv_case(dev, "xsect-n", F00, F00, F005, F01);
    /* 奥 — z=2 は外、z=0.95 は交差 */
    csv_case(dev, "out-f", F00, F00, F20, F01);
    csv_case(dev, "xsect-f", F00, F00, F095, F01);
    /* 全部と交差 — 中心 0.5 半径 3.33 */
    csv_case(dev, "big", F00, F00, F05, F33);
    /* 半径 0 — 中心だけの判定 */
    csv_case(dev, "zero-r", F00, F00, F05, F00);
    csv_case(dev, "zero-r-out", F30, F00, F05, F00);

    /* 複数の球 — 3 つをひとつの呼び出しで */
    centers[0].x = F00;
    centers[0].y = F00;
    centers[0].z = F05;
    centers[1].x = F30;
    centers[1].y = F00;
    centers[1].z = F05;
    centers[2].x = F00;
    centers[2].y = F00;
    centers[2].z = F005;
    radii[0] = F01;
    radii[1] = F01;
    radii[2] = F01;
    out3[0] = out3[1] = out3[2] = out3[3] = 0xdeadbeef;
    hr = dev->vtbl->compute_sphere_visibility(dev, centers, radii, 3, 0, out3);
    put("multi=");
    put_hex((DWORD)hr);
    put("-b0");
    put_hex(out3[0]);
    put("-b1");
    put_hex(out3[1]);
    put("-b2");
    put_hex(out3[2]);
    put("\r\n");

    /* 数 0 */
    hr = dev->vtbl->compute_sphere_visibility(dev, centers, radii, 0, 0, out3);
    line("count0", (DWORD)hr);
    /* フラグ非零 */
    hr = dev->vtbl->compute_sphere_visibility(dev, centers, radii, 1, 1, out3);
    line("flags1", (DWORD)hr);
    /* 半径が負 */
    one_center[0].x = F00;
    one_center[0].y = F00;
    one_center[0].z = F05;
    one_radius[0] = FM1;
    one_out[0] = 0xdeadbeef;
    hr = dev->vtbl->compute_sphere_visibility(dev, one_center, one_radius, 1, 0, one_out);
    put("negr=");
    put_hex((DWORD)hr);
    put("-bits");
    put_hex(one_out[0]);
    put("\r\n");

    /* world の平行移動 x+3 — ワールドの (3,0,0.5) は錐台の中になるはず */
    dev->vtbl->set_transform(dev, 1, move);
    csv_case(dev, "moved-in", F30, F00, F05, F01);
    csv_case(dev, "moved-out", F00, F00, F05, F01);
    /* 決定的な検証 — ワールドの (-3,0,0.5) は x+3 で錐台の中央に写る。
       変換を見るなら 0、見ないなら左に外 */
    csv_case(dev, "moved-neg", FM3, F00, F05, F01);
    dev->vtbl->set_transform(dev, 1, ident);

    /* 投影に平行移動を入れても同じか — 合成なら同じく写る */
    dev->vtbl->set_transform(dev, 3, move);
    csv_case(dev, "projmoved-neg", FM3, F00, F05, F01);
    dev->vtbl->set_transform(dev, 3, ident);

    /* view だけに入れても同じか */
    dev->vtbl->set_transform(dev, 2, move);
    csv_case(dev, "viewmoved-neg", FM3, F00, F05, F01);
    dev->vtbl->set_transform(dev, 2, ident);

    /* 逆行列を持たない行列 — 零行列ではエラーになるか */
    dev->vtbl->set_transform(dev, 3, zero16);
    one_out[0] = 0xdeadbeef;
    hr = dev->vtbl->compute_sphere_visibility(dev, one_center, radii, 1, 0, one_out);
    put("sing=");
    put_hex((DWORD)hr);
    put("-bits");
    put_hex(one_out[0]);
    put("\r\n");
    dev->vtbl->set_transform(dev, 3, ident);

    ExitProcess(42);
    return 0;
}
