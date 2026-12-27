/*
 * D3DXFillTexture (d3dx9_35.dll) が、渡した関数を呼ぶ順と引数と、返した色をテクスチャの形式へ書く丸め方。
 *
 * 装置は d3dxtexfake.h、テクスチャは d3dxtexobject.h の自作の物。
 */
#include "d3dxtexobject.h"

typedef void(WINAPI *FILL)(DWORD *out, const DWORD *coordinate, const DWORD *size, void *data);
IMPORT HRESULT WINAPI D3DXCreateTexture(void *device, DWORD width, DWORD height, DWORD mips, DWORD usage, DWORD format, DWORD pool, void **texture);
IMPORT HRESULT WINAPI D3DXFillTexture(void *texture, FILL function, void *data);

static const DWORD VALUES[] = {0x00000000u, 0x3F800000u, 0x3F000000u, 0xBF800000u, 0x40000000u, 0x3B008081u, 0x3BC0C0C1u, 0x3F000000u, 0x3F7F7F7Fu, 0x3C842108u, 0x3F000000u, 0x3C020821u, 0x3D088889u, 0x3F000000u, 0x3E800000u, 0x3F400000u, 0x3EFFFFFDu, 0x7FC00000u, 0x7F800000u, 0xFF800000u, 0x3F000001u, 0x3EFFFFFFu};
#define COUNT (sizeof VALUES / sizeof *VALUES)

static DWORD calls, shift;

static void WINAPI paint(DWORD *out, const DWORD *coordinate, const DWORD *size, void *data) {
    DWORD i;
    DWORD list[8];
    for (i = 0; i < 4; i++) {
        list[i] = out[i];
    }
    list[4] = coordinate[0];
    list[5] = coordinate[1];
    list[6] = size[0];
    list[7] = size[1];
    said("fill", (DWORD)data, list, 8);
    for (i = 0; i < 4; i++) {
        out[i] = VALUES[(calls * 4 + i + shift) % COUNT];
    }
    calls++;
}

/* 何も書かない関数。色の初めの値が分かる。 */
static void WINAPI untouched(DWORD *out, const DWORD *coordinate, const DWORD *size, void *data) {
    (void)out, (void)coordinate, (void)size, (void)data;
    put("untouched\r\n");
}

static void last(HRESULT hr) {
    line("error", GetLastError());
    line("=", (DWORD)hr);
    contents();
}

static void filled(const char *name, DWORD width, DWORD height, DWORD mips, DWORD format, DWORD pool, FILL function, DWORD from) {
    void *texture = NULL;
    put(name);
    put("\r\n");
    D3DXCreateTexture(device, width, height, mips, 0, format, pool, &texture);
    if (texture == NULL) {
        put("no texture\r\n");
        return;
    }
    calls = 0;
    shift = from;
    SetLastError(0);
    last(D3DXFillTexture(texture, function, (void *)0x12345678u));
}

static void cases(void) {
    DWORD shift_;
    filled("levels", 4, 2, 0, A8R8G8B8, POOL_MANAGED, paint, 0);
    for (shift_ = 1; shift_ < 6; shift_++) {
        filled("a8r8g8b8", 4, 4, 1, A8R8G8B8, POOL_MANAGED, paint, shift_ * 4 + 1);
    }
    filled("x8r8g8b8", 4, 4, 1, X8R8G8B8, POOL_MANAGED, paint, 0);
    filled("r5g6b5", 4, 4, 1, R5G6B5, POOL_MANAGED, paint, 0);
    filled("r5g6b5 shifted", 4, 4, 1, R5G6B5, POOL_MANAGED, paint, 7);
    filled("x1r5g5b5", 4, 4, 1, 24, POOL_MANAGED, paint, 0);
    filled("a1r5g5b5", 4, 4, 1, 25, POOL_MANAGED, paint, 0);
    filled("a4r4g4b4", 4, 4, 1, A4R4G4B4, POOL_MANAGED, paint, 0);
    filled("a4r4g4b4 shifted", 4, 4, 1, A4R4G4B4, POOL_MANAGED, paint, 9);
    filled("a8", 4, 4, 1, 28, POOL_MANAGED, paint, 0);
    filled("l8", 4, 4, 1, 50, POOL_MANAGED, paint, 0);
    filled("a8l8", 4, 4, 1, 51, POOL_MANAGED, paint, 0);
    filled("a2b10g10r10", 4, 4, 1, 31, POOL_MANAGED, paint, 0);
    filled("untouched", 2, 2, 1, A8R8G8B8, POOL_MANAGED, untouched, 0);
    filled("default pool", 2, 2, 1, A8R8G8B8, POOL_DEFAULT, paint, 0);
    filled("npot", 3, 3, 0, A8R8G8B8, POOL_MANAGED, paint, 0);
    put("null texture\r\n");
    SetLastError(0);
    last(D3DXFillTexture(NULL, paint, NULL));
}

static void null_function(void) {
    void *texture = NULL;
    put("null function\r\n");
    D3DXCreateTexture(device, 2, 2, 1, 0, A8R8G8B8, POOL_MANAGED, &texture);
    SetLastError(0);
    last(D3DXFillTexture(texture, NULL, NULL));
}

void entry(void) {
    setup("d3dxfill");
    objects();
    cases();
    null_function();
    put("d3dxfill: end\r\n");
    ExitProcess(42);
}
