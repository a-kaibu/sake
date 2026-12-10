/*
 * Direct3D 7 のクリップの状態と面: SetClipStatus/GetClipStatus・Set/GetClipPlane の規則を測る。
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
    void *set_transform;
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
    HRESULT(WINAPI *set_clip_status)(DEV *self, void *status);
    HRESULT(WINAPI *get_clip_status)(DEV *self, void *out);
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
    HRESULT(WINAPI *set_clip_plane)(DEV *self, DWORD index, void *plane);
    HRESULT(WINAPI *get_clip_plane)(DEV *self, DWORD index, void *out);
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

static void copy8(DWORD *to, const DWORD *from) {
    DWORD i;
    for (i = 0; i < 8; i = i + 1) to[i] = from[i];
}

static void fill8(DWORD *to, DWORD value) {
    DWORD i;
    for (i = 0; i < 8; i = i + 1) to[i] = value;
}

static void put8(const char *name, const DWORD *values) {
    DWORD i;
    put(name);
    put("=");
    for (i = 0; i < 8; i = i + 1) {
        put(" ");
        put_hex(values[i]);
    }
    put("\r\n");
}

static void put4(const char *name, const DWORD *values) {
    DWORD i;
    put(name);
    put("=");
    for (i = 0; i < 4; i = i + 1) {
        put(" ");
        put_hex(values[i]);
    }
    put("\r\n");
}

static void set_and_get_clip_status(DEV *dev, const char *tag, DWORD *input, DWORD *work) {
    put(tag);
    put(".set=");
    put_hex((DWORD)dev->vtbl->set_clip_status(dev, input));
    put("\r\n");
    fill8(work, 0xa5a5a5a5);
    put(tag);
    put(".get=");
    put_hex((DWORD)dev->vtbl->get_clip_status(dev, work));
    put("\r\n");
    copy8(input, work);
    put8(tag, input);
}

static void get_clip_plane(DEV *dev, const char *tag, DWORD index, DWORD *plane) {
    plane[0] = 0xdead;
    plane[1] = 0xdead;
    plane[2] = 0xdead;
    plane[3] = 0xdead;
    put(tag);
    put(".get=");
    put_hex((DWORD)dev->vtbl->get_clip_plane(dev, index, plane));
    put("\r\n");
    put4(tag, plane);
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
    DWORD cs[8];
    DWORD def[8];
    DWORD plane[4];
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

    fill8(cs, 0xa5a5a5a5);
    line("cs-get0", (DWORD)dev->vtbl->get_clip_status(dev, cs));
    put8("cs0", cs);
    copy8(def, cs);

    fill8(cs, 0x11223344);
    set_and_get_clip_status(dev, "csbad", cs, cs);

    copy8(cs, def);
    set_and_get_clip_status(dev, "csdef", cs, cs);

    fill8(cs, 0);
    set_and_get_clip_status(dev, "cszero", cs, cs);

    fill8(cs, 0);
    cs[0] = 2;
    cs[1] = 0x1000;
    set_and_get_clip_status(dev, "cspart", cs, cs);

    fill8(cs, 0);
    cs[0] = 1;
    cs[1] = 0xffffffff;
    set_and_get_clip_status(dev, "csfl1bad", cs, cs);

    fill8(cs, 0);
    cs[0] = 1;
    cs[1] = 0x01fff000;
    set_and_get_clip_status(dev, "csfl1", cs, cs);

    fill8(cs, 0);
    cs[0] = 3;
    set_and_get_clip_status(dev, "csfl3", cs, cs);

    fill8(cs, 0);
    cs[0] = 4;
    set_and_get_clip_status(dev, "csfl4", cs, cs);

    fill8(cs, 0);
    cs[0] = 7;
    set_and_get_clip_status(dev, "csfl7", cs, cs);

    /* minx > maxx (1.0, 0.0) の extents2 */
    fill8(cs, 0);
    cs[0] = 2;
    cs[2] = 0x3f800000;
    cs[3] = 0;
    set_and_get_clip_status(dev, "csinv", cs, cs);

    /* NaN を含む extents2 */
    fill8(cs, 0);
    cs[0] = 2;
    cs[2] = 0x7fc00000;
    set_and_get_clip_status(dev, "csnan", cs, cs);

    get_clip_plane(dev, "cpd0", 0, plane);
    get_clip_plane(dev, "cpd1", 1, plane);
    get_clip_plane(dev, "cpd2", 2, plane);
    get_clip_plane(dev, "cpd3", 3, plane);
    get_clip_plane(dev, "cpd31", 31, plane);

    plane[0] = 0x3f800000;
    plane[1] = 0;
    plane[2] = 0;
    plane[3] = 0x3f000000;
    line("cp-set0", (DWORD)dev->vtbl->set_clip_plane(dev, 0, plane));
    get_clip_plane(dev, "cp0", 0, plane);

    line("cp-set99", (DWORD)dev->vtbl->set_clip_plane(dev, 99, plane));

    plane[0] = 0;
    plane[1] = 0x3f800000;
    plane[2] = 0;
    plane[3] = 0;
    line("cp-set1", (DWORD)dev->vtbl->set_clip_plane(dev, 1, plane));
    get_clip_plane(dev, "cp1", 1, plane);
    plane[0] = 0;
    plane[1] = 0;
    plane[2] = 0x3f800000;
    plane[3] = 0xbf000000;
    line("cp-set31", (DWORD)dev->vtbl->set_clip_plane(dev, 31, plane));
    get_clip_plane(dev, "cp31", 31, plane);
    get_clip_plane(dev, "cp0again", 0, plane);

    line("cp-setmax", (DWORD)dev->vtbl->set_clip_plane(dev, 0xffffffff, plane));

    (void)rt;
    ExitProcess(42);
    return 42;
}
