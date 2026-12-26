/*
 * D3DXCheckTextureRequirements・D3DXCreateTexture (d3dx9_35.dll) が装置に何を聞き、大きさ・段・形式をどう直すか。
 *
 * 能力と対応する形式を好きに答える自作の装置と IDirect3D9 を渡し、呼ばれた方法と引数、直した値を書く。
 */
#include "out.h"
#include "guard.h"

typedef long HRESULT;

IMPORT HRESULT WINAPI D3DXCheckTextureRequirements(void *device, DWORD *width, DWORD *height, DWORD *mips, DWORD usage, DWORD *format, DWORD pool);
IMPORT HRESULT WINAPI D3DXCreateTexture(void *device, DWORD width, DWORD height, DWORD mips, DWORD usage, DWORD format, DWORD pool, void **texture);

enum { CAPS_WORDS = 76, TEXTURE_CAPS = 15, MAX_WIDTH = 22, MAX_HEIGHT = 23, MAX_VOLUME = 24, MAX_ASPECT = 26, DEVICE_TYPE = 0, VS_VERSION = 49, PS_VERSION = 51 };

static DWORD caps[CAPS_WORDS];
static DWORD logging = 1;
/* CheckDeviceFormat が受ける形式 (空ならどれも受ける)。 */
static const DWORD *supported;
static DWORD supported_count;

static void values(const char *name, const DWORD *list, DWORD count) {
    DWORD i;
    if (!logging) {
        return;
    }
    put(name);
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(list[i]);
    }
    put("\r\n");
}

static void *d3d_table[17];
static void **d3d[1] = {d3d_table};
static void *table[119];
static void **device[1] = {table};

static HRESULT WINAPI query(void *self, const void *iid, void **found) {
    (void)self;
    (void)iid;
    *found = NULL;
    values("query", NULL, 0);
    return (HRESULT)0x80004002;
}

static DWORD WINAPI add_ref(void *self) {
    values(self == (void *)d3d ? "d3d.addref" : "addref", NULL, 0);
    return 2;
}

static DWORD WINAPI release(void *self) {
    values(self == (void *)d3d ? "d3d.release" : "release", NULL, 0);
    return 1;
}

static HRESULT WINAPI get_direct3d(void *self, void **to) {
    (void)self;
    values("GetDirect3D", NULL, 0);
    *to = d3d;
    return 0;
}

static HRESULT WINAPI get_caps(void *self, DWORD *to) {
    DWORD i;
    (void)self;
    values("GetDeviceCaps", NULL, 0);
    for (i = 0; i < CAPS_WORDS; i++) {
        to[i] = caps[i];
    }
    return 0;
}

static HRESULT WINAPI get_display_mode(void *self, DWORD chain, DWORD *mode) {
    (void)self;
    values("GetDisplayMode", &chain, 1);
    mode[0] = 640;
    mode[1] = 480;
    mode[2] = 60;
    mode[3] = 22;
    return 0;
}

static HRESULT WINAPI get_creation_parameters(void *self, DWORD *to) {
    (void)self;
    values("GetCreationParameters", NULL, 0);
    to[0] = 0;
    to[1] = 1;
    to[2] = 0;
    to[3] = 0x20;
    return 0;
}

static HRESULT WINAPI check_format(void *self, DWORD adapter, DWORD type, DWORD display, DWORD usage, DWORD resource, DWORD format) {
    DWORD i, list[6];
    (void)self;
    list[0] = adapter;
    list[1] = type;
    list[2] = display;
    list[3] = usage;
    list[4] = resource;
    list[5] = format;
    values("CheckDeviceFormat", list, 6);
    for (i = 0; i < supported_count; i++) {
        if (supported[i] == format) {
            return 0;
        }
    }
    return supported_count ? (HRESULT)0x8876086A : 0;
}

static HRESULT WINAPI get_adapter_mode(void *self, DWORD adapter, DWORD *mode) {
    (void)self;
    values("GetAdapterDisplayMode", &adapter, 1);
    mode[0] = 640;
    mode[1] = 480;
    mode[2] = 60;
    mode[3] = 22;
    return 0;
}

static HRESULT WINAPI create_texture(void *self, DWORD width, DWORD height, DWORD mips, DWORD usage, DWORD format, DWORD pool, void **texture, void *shared) {
    DWORD list[7];
    (void)self;
    list[0] = width;
    list[1] = height;
    list[2] = mips;
    list[3] = usage;
    list[4] = format;
    list[5] = pool;
    list[6] = shared != NULL;
    values("CreateTexture", list, 7);
    *texture = (void *)0x1234;
    return 0;
}

static void check(DWORD width, DWORD height, DWORD mips, DWORD usage, DWORD format, DWORD pool) {
    DWORD list[6], w = width, h = height, m = mips, f = format;
    HRESULT hr;
    list[0] = width;
    list[1] = height;
    list[2] = mips;
    list[3] = usage;
    list[4] = format;
    list[5] = pool;
    put("check");
    logging = 1;
    values("", list, 6);
    hr = D3DXCheckTextureRequirements(device, &w, &h, &m, usage, &f, pool);
    list[0] = (DWORD)hr;
    list[1] = w;
    list[2] = h;
    list[3] = m;
    list[4] = f;
    values("=", list, 5);
}

static void make(DWORD width, DWORD height, DWORD mips, DWORD usage, DWORD format, DWORD pool) {
    DWORD list[6];
    void *texture = (void *)0xAAAAAAAAu;
    HRESULT hr;
    list[0] = width;
    list[1] = height;
    list[2] = mips;
    list[3] = usage;
    list[4] = format;
    list[5] = pool;
    put("create");
    values("", list, 6);
    hr = D3DXCreateTexture(device, width, height, mips, usage, format, pool, &texture);
    list[0] = (DWORD)hr;
    list[1] = (DWORD)texture;
    values("=", list, 2);
}

static void null_device(void) {
    DWORD w = 1, h = 1, m = 1, f = 21;
    line("null.check", (DWORD)D3DXCheckTextureRequirements(NULL, &w, &h, &m, 0, &f, 0));
}

static void tried(const char *name, void (*body)(void)) {
    if (escapes(body)) {
        put(name);
        line(".raised", raised);
    }
}

void entry(void) {
    DWORD w = 33, h = 17;
    table[0] = (void *)query;
    table[1] = (void *)add_ref;
    table[2] = (void *)release;
    table[6] = (void *)get_direct3d;
    table[7] = (void *)get_caps;
    table[8] = (void *)get_display_mode;
    table[9] = (void *)get_creation_parameters;
    table[23] = (void *)create_texture;
    d3d_table[0] = (void *)query;
    d3d_table[1] = (void *)add_ref;
    d3d_table[2] = (void *)release;
    d3d_table[8] = (void *)get_adapter_mode;
    d3d_table[10] = (void *)check_format;
    caps[DEVICE_TYPE] = 1;
    caps[TEXTURE_CAPS] = 0x4000;
    caps[MAX_WIDTH] = 4096;
    caps[MAX_HEIGHT] = 4096;
    caps[MAX_VOLUME] = 512;
    caps[MAX_ASPECT] = 8192;
    caps[VS_VERSION] = 0xFFFE0300u;
    caps[PS_VERSION] = 0xFFFF0300u;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3dxtexture: start\r\n");
    check(33, 17, 1, 0, 21, 0);
    check(0, 0, 0, 0, 0, 0);
    check(0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0, 0xFFFFFFFFu, 1);
    check(8192, 1, 0, 0, 20, 2);
    make(33, 17, 0, 0, 0, 1);
    make(0xFFFFFFFEu, 100, 3, 0x200, 22, 0);
    logging = 0;
    put("sizes.only:\r\n");
    line("sizes", (DWORD)D3DXCheckTextureRequirements(device, &w, &h, NULL, 0, NULL, 0));
    logging = 1;
    values("", &w, 1);
    values("", &h, 1);
    tried("null", null_device);
    put("d3dxtexture: end\r\n");
    ExitProcess(42);
}
