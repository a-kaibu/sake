/*
 * D3DXLoadSurfaceFromSurface (d3dx9_35.dll) が面を呼ぶ順と書く画素、D3DXCreateBuffer の作るバッファ。
 *
 * 装置は d3dxtexfake.h、テクスチャは d3dxtexobject.h の自作の物。
 */
#include "d3dxtexobject.h"

IMPORT HRESULT WINAPI D3DXLoadSurfaceFromSurface(void *to, const void *to_palette, const long *to_rect, void *from, const void *from_palette, const long *from_rect, DWORD filter, DWORD key);
IMPORT HRESULT WINAPI D3DXCreateBuffer(DWORD size, void **buffer);

typedef void *(WINAPI *POINTER_OF)(void *buffer);
typedef DWORD(WINAPI *SIZE_OF)(void *buffer);
typedef DWORD(WINAPI *RELEASE_OF)(void *buffer);

static struct texture *source(DWORD width, DWORD height, DWORD format) {
    void *texture = NULL;
    DWORD i;
    struct texture *t;
    make_texture(device, width, height, 1, 0, format, POOL_MANAGED, &texture, NULL);
    t = texture;
    for (i = 0; i < LEVEL_BYTES; i++) {
        t->bits[0][i] = (BYTE)(i * 37u + 11u);
    }
    return t;
}

static HRESULT WINAPI surf_device(void *self, void **found) {
    said("surf.device", level_of(self), NULL, 0);
    *found = device;
    return 0;
}
static DWORD WINAPI surf_type(void *self) {
    said("surf.gettype", level_of(self), NULL, 0);
    return 1;
}

static void last(HRESULT hr) {
    line("error", GetLastError());
    line("=", (DWORD)hr);
    contents();
}

static void loaded(const char *name, DWORD width, DWORD height, DWORD format, const long *to_rect, DWORD to_width, DWORD to_height, DWORD to_format, const long *from_rect, DWORD filter, DWORD key) {
    struct texture *from, *to;
    void *texture = NULL;
    HRESULT hr;
    put(name);
    put("\r\n");
    from = source(width, height, format);
    make_texture(device, to_width, to_height, 1, 0, to_format, POOL_MANAGED, &texture, NULL);
    to = texture;
    SetLastError(0);
    hr = D3DXLoadSurfaceFromSurface(&to->surface[0], NULL, to_rect, &from->surface[0], NULL, from_rect, filter, key);
    last(hr);
}

static void buffer(const char *name, DWORD size) {
    void *out = (void *)0x11111111u;
    HRESULT hr;
    put(name);
    put("\r\n");
    SetLastError(0);
    hr = D3DXCreateBuffer(size, &out);
    line("error", GetLastError());
    line("=", (DWORD)hr);
    if (out == NULL || out == (void *)0x11111111u) {
        line("out", (DWORD)out);
    } else {
        void **table = *(void ***)out;
        line("size", ((SIZE_OF)table[4])(out));
        line("pointer", ((POINTER_OF)table[3])(out) != NULL);
        line("release", ((RELEASE_OF)table[2])(out));
    }
}

static void cases(void) {
    static const long inner[4] = {1, 0, 3, 2};
    static const long corner[4] = {0, 0, 2, 2};
    static const long outside[4] = {0, 0, 5, 2};
    HRESULT hr;
    loaded("same", 4, 4, A8R8G8B8, NULL, 4, 4, A8R8G8B8, NULL, 1, 0);
    loaded("to 565", 4, 4, A8R8G8B8, NULL, 4, 4, R5G6B5, NULL, 0xFFFFFFFFu, 0);
    loaded("from 565", 4, 4, R5G6B5, NULL, 4, 4, A8R8G8B8, NULL, 1, 0);
    loaded("shrink", 4, 4, A8R8G8B8, NULL, 2, 2, A8R8G8B8, NULL, 0xFFFFFFFFu, 0);
    loaded("grow point", 2, 2, A8R8G8B8, NULL, 4, 4, A8R8G8B8, NULL, 2, 0);
    loaded("rects", 4, 4, A8R8G8B8, corner, 4, 4, A8R8G8B8, inner, 1, 0);
    loaded("key", 4, 4, A8R8G8B8, NULL, 4, 4, A8R8G8B8, NULL, 1, 0xEF14395Eu);
    loaded("filter 0", 4, 4, A8R8G8B8, NULL, 4, 4, A8R8G8B8, NULL, 0, 0);
    loaded("to rect outside", 4, 4, A8R8G8B8, outside, 4, 4, A8R8G8B8, NULL, 1, 0);
    loaded("from rect outside", 4, 4, A8R8G8B8, NULL, 4, 4, A8R8G8B8, outside, 1, 0);
    loaded("dxt1 to 8888", 4, 4, DXT1, NULL, 4, 4, A8R8G8B8, NULL, 1, 0);
    loaded("8888 to dxt1", 4, 4, A8R8G8B8, NULL, 4, 4, DXT1, NULL, 1, 0);
    loaded("dxt1 to dxt1", 4, 4, DXT1, NULL, 4, 4, DXT1, NULL, 1, 0);
    put("null surfaces\r\n");
    SetLastError(0);
    hr = D3DXLoadSurfaceFromSurface(NULL, NULL, NULL, NULL, NULL, NULL, 1, 0);
    last(hr);
    buffer("buffer 16", 16);
    buffer("buffer 0", 0);
    buffer("buffer huge", 0x7FFFFFF0u);
    put("buffer null out\r\n");
    SetLastError(0);
    hr = D3DXCreateBuffer(4, NULL);
    line("error", GetLastError());
    line("=", (DWORD)hr);
}

void entry(void) {
    setup("d3dxsurf");
    objects();
    surface_table[3] = (void *)surf_device;
    surface_table[10] = (void *)surf_type;
    cases();
    put("d3dxsurf: end\r\n");
    ExitProcess(42);
}
