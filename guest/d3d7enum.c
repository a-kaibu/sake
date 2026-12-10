/*
 * Direct3D 7 の装置の列挙 (D3D1): DirectDrawCreateEx で DirectDraw7 を作り、QueryInterface で
 * IDirect3D7 を得て、EnumDevices で装置を順に呼び返す。装置の GUID・名・説明と D3DDEVICEDESC7
 * (caps) のバイト列、呼び返しが途中で止めるときの EnumDevices の結果を書く。
 *
 * 出力には実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"

typedef long HRESULT;
typedef unsigned char BYTE;
typedef unsigned short WORD;
typedef void *HWND;
typedef void *HMODULE;
typedef struct {
    DWORD d1;
    WORD d2;
    WORD d3;
    BYTE d4[8];
} GUID;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE mod, const char *name);

typedef struct D7V D7V;
typedef struct D7 D7;
typedef struct DDV DDV;
typedef struct DD DD;

#define METHOD(name, ...) HRESULT(WINAPI *name)(__VA_ARGS__)
#define UNKNOWN(type) \
    METHOD(query_interface, type *self, const GUID *iid, void **object); \
    DWORD(WINAPI *add_ref)(type *self); \
    DWORD(WINAPI *release)(type *self)

typedef HRESULT(WINAPI *ENUM7CB)(char *desc, char *name, void *caps, void *ctx);

struct D7V {
    UNKNOWN(D7);
    METHOD(enum_devices, D7 *self, ENUM7CB cb, void *ctx);
    METHOD(create_device, D7 *self, const GUID *guid, void *surface, void **device);
    METHOD(create_vertex_buffer, D7 *self, void *desc, void **vb, DWORD flags);
    METHOD(enum_zbuffer_formats, D7 *self, const GUID *guid, void *cb, void *ctx);
    METHOD(evict_managed_textures, D7 *self);
};

struct D7 {
    D7V *vtbl;
};

struct DDV {
    UNKNOWN(DD);
    METHOD(compact, DD *self);
    METHOD(create_clipper, DD *self, DWORD flags, void **clipper, void *outer);
    METHOD(create_palette, DD *self, DWORD flags, void *entries, void **palette, void *outer);
    METHOD(create_surface, DD *self, void *desc, void **surface, void *outer);
    METHOD(duplicate_surface, DD *self, void *surface, void **copy);
    METHOD(enum_display_modes, DD *self, DWORD flags, void *desc, void *context, void *callback);
    METHOD(enum_surfaces, DD *self, DWORD flags, void *desc, void *context, void *callback);
    METHOD(flip_to_gdi_surface, DD *self);
    METHOD(get_caps, DD *self, void *driver, void *emulated);
    METHOD(get_display_mode, DD *self, void *desc);
    METHOD(get_four_cc_codes, DD *self, DWORD *count, DWORD *codes);
    METHOD(get_gdi_surface, DD *self, void **surface);
    METHOD(get_monitor_frequency, DD *self, DWORD *frequency);
    METHOD(get_scan_line, DD *self, DWORD *line);
    METHOD(get_vertical_blank_status, DD *self, BOOL *status);
    METHOD(initialize, DD *self, GUID *guid);
    METHOD(restore_display_mode, DD *self);
    METHOD(set_cooperative_level, DD *self, HWND hwnd, DWORD flags);
    METHOD(set_display_mode, DD *self, DWORD width, DWORD height, DWORD bits, DWORD refresh, DWORD flags);
    METHOD(wait_for_vertical_blank, DD *self, DWORD flags, HANDLE event);
    METHOD(get_available_vid_mem, DD *self, void *caps, DWORD *total, DWORD *free);
    METHOD(get_surface_from_dc, DD *self, void *dc, void **surface);
    METHOD(restore_all_surfaces, DD *self);
    METHOD(test_cooperative_level, DD *self);
    METHOD(get_device_identifier, DD *self, void *identifier, DWORD flags);
    METHOD(start_mode_test, DD *self, void *modes, DWORD count, DWORD flags);
    METHOD(evaluate_mode, DD *self, DWORD flags, DWORD *timeout);
};

struct DD {
    DDV *vtbl;
};

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};

static void hexdump(const BYTE *bytes, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        static const char digits[] = "0123456789abcdef";
        char pair[3];
        pair[0] = digits[bytes[i] >> 4];
        pair[1] = digits[bytes[i] & 15];
        pair[2] = 0;
        put(pair);
    }
}

/* caps の中の装置の GUID は D3DDEVICEDESC7 の先頭からの決まった位置にある。
 * 構造体の並びは DX7 SDK の d3dtypes.h: dwDevCaps 等の DWORD 26 個と WORD 4 個と
 * float 2 個の後に deviceGUID — ただし正確な位置は実機の出力で確かめるため、
 * ここでは caps の全体を書く。 */
static int stop_at;

static DWORD seen;

static HRESULT WINAPI enum7_cb(char *desc, char *name, void *caps, void *ctx) {
    put("dev ");
    put(name);
    put(" | ");
    put(desc);
    put(" ctx=");
    put_hex((DWORD)(size_t)ctx);
    put("\r\n");
    put("caps ");
    hexdump((const BYTE *)caps, 236);
    put("\r\n");
    seen++;
    if (seen == (DWORD)stop_at) {
        return 0; /* D3DENUMRET_CANCEL */
    }
    return 1; /* D3DENUMRET_OK */
}

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    D7 *d7;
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
        d7 = NULL;
        hr = dd7->vtbl->query_interface(dd7, &IID_D3D7, (void **)&d7);
        line("qi", (DWORD)hr);
        if (hr == 0) {
            /* 全部を列挙する */
            seen = 0;
            stop_at = 0;
            hr = d7->vtbl->enum_devices(d7, enum7_cb, (void *)0x1234);
            line("enum-all", (DWORD)hr);
            line("seen", seen);
            /* 二つ目で止める — EnumDevices の結果は */
            seen = 0;
            stop_at = 2;
            hr = d7->vtbl->enum_devices(d7, enum7_cb, (void *)0x5678);
            line("enum-stop2", (DWORD)hr);
            line("seen", seen);
            /* 一つ目で止める */
            seen = 0;
            stop_at = 1;
            hr = d7->vtbl->enum_devices(d7, enum7_cb, (void *)0x9abc);
            line("enum-stop1", (DWORD)hr);
            line("seen", seen);
        }
    }
    return 42;
}
