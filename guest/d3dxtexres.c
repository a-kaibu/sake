/*
 * D3DXCreateTextureFromResource{A,W}{,Ex} (d3dx9_35.dll) がどの種類の資源を引き、装置とテクスチャに何を呼び、失敗で何を返すか。
 *
 * 装置は d3dxtexfake.h、テクスチャと面は d3dxtexobject.h の自作の物。失敗は答えと GetLastError を書く。
 */
#include "d3dxtexobject.h"

IMPORT HRESULT WINAPI D3DXCreateTextureFromResourceA(void *device, void *module, const char *name, void **texture);
IMPORT HRESULT WINAPI D3DXCreateTextureFromResourceW(void *device, void *module, const unsigned short *name, void **texture);
IMPORT HRESULT WINAPI D3DXCreateTextureFromResourceExA(void *device, void *module, const char *name, DWORD width, DWORD height, DWORD mips,
    DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);
IMPORT HRESULT WINAPI D3DXCreateTextureFromResourceExW(void *device, void *module, const unsigned short *name, DWORD width, DWORD height,
    DWORD mips, DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);
IMPORT HRESULT WINAPI D3DXGetImageInfoFromResourceA(void *module, const char *name, DWORD *info);
IMPORT HRESULT WINAPI D3DXGetImageInfoFromResourceW(void *module, const unsigned short *name, DWORD *info);
IMPORT void *WINAPI GetModuleHandleA(const char *name);

static const unsigned short DATA_W[] = {'D', 'A', 'T', 'A', 0};
static const unsigned short PICT_W[] = {'p', 'i', 'c', 't', 0};
static const unsigned short NONE_W[] = {'N', 'O', 'N', 'E', 0};

static void last(HRESULT hr, const void *texture) {
    line("error", GetLastError());
    ended(hr, texture);
}

static void of_a(const char *name, void *given, void *module, const char *resource) {
    void *texture = (void *)0xAAAAAAAAu;
    HRESULT hr;
    put(name);
    put("\r\n");
    SetLastError(0);
    hr = D3DXCreateTextureFromResourceA(given, module, resource, &texture);
    last(hr, texture);
}

static void of_w(const char *name, void *module, const unsigned short *resource) {
    void *texture = (void *)0xAAAAAAAAu;
    HRESULT hr;
    put(name);
    put("\r\n");
    SetLastError(0);
    hr = D3DXCreateTextureFromResourceW(device, module, resource, &texture);
    last(hr, texture);
}

/* 2x2 の R5G6B5 へ縮めるように頼む。wide なら W の版。 */
static void extended_(const char *name, const char *resource, const unsigned short *wide) {
    void *texture = (void *)0xAAAAAAAAu;
    DWORD info[7], i;
    HRESULT hr;
    for (i = 0; i < 7; i++) {
        info[i] = 0xBBBBBBBBu;
    }
    put(name);
    put("\r\n");
    SetLastError(0);
    hr = wide == NULL
        ? D3DXCreateTextureFromResourceExA(device, NULL, resource, 2, 2, 1, 0, R5G6B5, POOL_MANAGED, D, D, 0, info, NULL, &texture)
        : D3DXCreateTextureFromResourceExW(device, NULL, wide, 2, 2, 1, 0, R5G6B5, POOL_MANAGED, D, D, 0, info, NULL, &texture);
    values("info", info, 7);
    last(hr, texture);
}

static void said_info(const char *name, void *module, const char *resource, const unsigned short *wide, int null) {
    DWORD info[7], i;
    HRESULT hr;
    for (i = 0; i < 7; i++) {
        info[i] = 0xBBBBBBBBu;
    }
    put(name);
    put("\r\n");
    SetLastError(0);
    hr = wide == NULL ? D3DXGetImageInfoFromResourceA(module, resource, null ? NULL : info)
                      : D3DXGetImageInfoFromResourceW(module, wide, null ? NULL : info);
    line("error", GetLastError());
    line("=", (DWORD)hr);
    values("info", info, 7);
}

static void infos(void) {
    said_info("info data", NULL, "DATA", NULL, 0);
    said_info("info bitmap", NULL, "PICT", NULL, 0);
    said_info("info palette", NULL, (const char *)8, NULL, 0);
    said_info("info palette file", NULL, "EIGHTFILE", NULL, 0);
    said_info("info opaque", NULL, "OPAQUE", NULL, 0);
    said_info("info alpha", NULL, "ALPHA", NULL, 0);
    said_info("info masks", NULL, "MASKS", NULL, 0);
    said_info("info png", NULL, "PNG", NULL, 0);
    said_info("info bare w", NULL, NULL, DATA_W, 0);
    said_info("info junk", NULL, "JUNK", NULL, 0);
    said_info("info missing", NULL, "NONE", NULL, 0);
    said_info("info null name", NULL, NULL, NULL, 0);
    said_info("info null out", NULL, "DATA", NULL, 1);
    said_info("info null out missing", NULL, "NONE", NULL, 1);
}

/* 索引の形式 format を同じ大きさで頼み、パレットの始めの 17 色を書く。 */
static void paletted(const char *name, const char *resource, DWORD format, DWORD key) {
    static DWORD palette[256];
    void *texture = (void *)0xAAAAAAAAu;
    DWORD i;
    HRESULT hr;
    for (i = 0; i < 256; i++) {
        palette[i] = 0xBBBBBBBBu;
    }
    put(name);
    put("\r\n");
    SetLastError(0);
    hr = D3DXCreateTextureFromResourceExA(device, NULL, resource, D, D, 1, 0, format, POOL_MANAGED, NONE, D, key, NULL, palette, &texture);
    values("palette", palette, 17);
    last(hr, texture);
}

static void cases(void) {
    void *self = GetModuleHandleA(NULL);
    of_a("data", device, NULL, "DATA");
    of_a("bitmap", device, NULL, "PICT");
    of_a("both", device, NULL, "BOTH");
    of_a("own module", device, self, "data");
    of_a("number", device, NULL, (const char *)7);
    of_a("hash number", device, NULL, "#7");
    of_a("palette", device, NULL, (const char *)8);
    of_a("masks", device, NULL, "MASKS");
    of_a("png", device, NULL, "PNG");
    of_a("bare", device, NULL, "BARE");
    of_w("data w", NULL, DATA_W);
    of_w("bitmap w", self, PICT_W);
    extended_("ex a", "PICT", NULL);
    extended_("ex w", NULL, DATA_W);
    extended = 1;
    of_a("ex device", device, NULL, "DATA");
    extended = 0;
    of_a("palette file", device, NULL, "EIGHTFILE");
    of_a("opaque", device, NULL, "OPAQUE");
    of_a("alpha", device, NULL, "ALPHA");
    extended_("ex palette", (const char *)8, NULL);
    extended_("ex palette file", "EIGHTFILE", NULL);
    paletted("p8", (const char *)8, 41, 0);
    paletted("p8 file", "EIGHTFILE", 41, 0);
    paletted("p8 default", (const char *)8, 0, 0);
    paletted("p8 key", (const char *)8, 0, 0xFF150F09u);
    paletted("true color", "PICT", 0, 0);
}

static void failures(void) {
    of_a("junk", device, NULL, "JUNK");
    of_a("other type", device, NULL, "OTHER");
    of_a("missing", device, NULL, "NONE");
    of_w("missing w", NULL, NONE_W);
    of_a("missing number", device, NULL, (const char *)99);
    of_a("empty name", device, NULL, "");
    of_a("null name", device, NULL, NULL);
    of_w("null name w", NULL, NULL);
    of_a("null device", NULL, NULL, "DATA");
    of_a("null device missing", NULL, NULL, "NONE");
    extended_("ex missing", "NONE", NULL);
    extended_("ex missing w", NULL, NONE_W);
    put("null out\r\n");
    SetLastError(0);
    last(D3DXCreateTextureFromResourceA(device, NULL, "DATA", NULL), (const void *)0xAAAAAAAAu);
    put("null out missing\r\n");
    SetLastError(0);
    last(D3DXCreateTextureFromResourceA(device, NULL, "NONE", NULL), (const void *)0xAAAAAAAAu);
}

void entry(void) {
    setup("d3dxtexres");
    objects();
    cases();
    failures();
    infos();
    put("d3dxtexres: end\r\n");
    ExitProcess(42);
}
