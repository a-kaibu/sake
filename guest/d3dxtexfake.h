/*
 * D3DX 9 のテクスチャの関数に渡す、能力と受ける形式を好きに答える自作の装置と IDirect3D9。呼ばれた方法と引数を書く。
 */
#ifndef SAKE_D3DXTEXFAKE_H
#define SAKE_D3DXTEXFAKE_H
#include "out.h"
#include "guard.h"

typedef long HRESULT;
typedef unsigned char BYTE;

IMPORT HRESULT WINAPI D3DXCheckTextureRequirements(void *device, DWORD *width, DWORD *height, DWORD *mips, DWORD usage, DWORD *format, DWORD pool);
IMPORT HRESULT WINAPI D3DXCreateTexture(void *device, DWORD width, DWORD height, DWORD mips, DWORD usage, DWORD format, DWORD pool, void **texture);

enum { CAPS_WORDS = 76, TEXTURE_CAPS = 15, MAX_WIDTH = 22, MAX_HEIGHT = 23, MAX_VOLUME = 24, MAX_ASPECT = 26, DEVICE_TYPE = 0, VS_VERSION = 49, PS_VERSION = 51 };

static DWORD caps[CAPS_WORDS];
static DWORD logging = 1;
/* CheckDeviceFormat が受ける形式 (空ならどれも受ける)。 */
static DWORD restricted;
/* 測る形式の並び (D3DX が聞く順)。 */
static const DWORD FORMATS[] = {20, 21, 22, 23, 24, 40, 41, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 50, 51, 52, 81, 60, 61, 62, 63, 64, 67,
    110, 117, 0x59565955u, 0x47424752u, 0x32595559u, 0x42475247u, 0x31545844u, 0x32545844u, 0x33545844u, 0x34545844u, 0x35545844u, 70, 82, 71, 73,
    75, 80, 77, 79, 83, 111, 112, 113, 114, 115, 116, 0x36314c41u, 0x36315220u};
#define FORMAT_COUNT (sizeof FORMATS / sizeof FORMATS[0])
static BYTE refused[FORMAT_COUNT];

static DWORD index_of(DWORD format) {
    DWORD i;
    for (i = 0; i < FORMAT_COUNT; i++) {
        if (FORMATS[i] == format) {
            return i;
        }
    }
    return FORMAT_COUNT;
}

static inline void values(const char *name, const DWORD *list, DWORD count) {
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

static DWORD extended;
static HRESULT refusal, direct3d_refusal, mode_refusal;

static HRESULT WINAPI query(void *self, const void *iid, void **found) {
    values("query", (const DWORD *)iid, 4);
    *found = extended ? self : NULL;
    return extended ? 0 : (HRESULT)0x80004002;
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
    if (direct3d_refusal) {
        return direct3d_refusal;
    }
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
    if (mode_refusal) {
        return mode_refusal;
    }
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
    /* GetDisplayMode が失敗したときの表示の形式は、D3DX が初期化していないスタックの値なので出さない。 */
    if (mode_refusal) {
        list[2] = 0;
    }
    values("CheckDeviceFormat", list, 6);
    if (!restricted) {
        return 0;
    }
    i = index_of(format);
    return i < FORMAT_COUNT && !refused[i] ? 0 : (HRESULT)0x8876086A;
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
    if (refusal) {
        return refusal;
    }
    *texture = (void *)0x1234;
    return 0;
}

static inline void check(DWORD width, DWORD height, DWORD mips, DWORD usage, DWORD format, DWORD pool) {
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

static void setup(const char *name) {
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
    put(name);
    put(": start\r\n");
}

#endif
