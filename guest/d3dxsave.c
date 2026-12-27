/*
 * D3DXSaveSurfaceToFileInMemory と D3DXSaveTextureToFileInMemory (d3dx9_35.dll) が、面とテクスチャを呼ぶ順と、作る画像ファイルのバイト列。
 *
 * 装置は d3dxtexfake.h、テクスチャは d3dxtexobject.h の自作の物。
 */
#include "d3dxtexobject.h"

enum { BMP = 0, JPG = 1, TGA = 2, PNG = 3, DDS = 4, PPM = 5, DIB = 6, HDR = 7, PFM = 8 };

IMPORT HRESULT WINAPI D3DXSaveSurfaceToFileInMemory(void **out, DWORD format, void *surface, const void *palette, const long *rect);
IMPORT HRESULT WINAPI D3DXSaveTextureToFileInMemory(void **out, DWORD format, void *texture, const void *palette);

typedef void *(WINAPI *POINTER_OF)(void *buffer);
typedef DWORD(WINAPI *SIZE_OF)(void *buffer);
typedef DWORD(WINAPI *RELEASE_OF)(void *buffer);

static void answered(HRESULT hr, void *out) {
    line("error", GetLastError());
    line("=", (DWORD)hr);
    if (out == NULL || out == (void *)0x11111111u) {
        line("out", (DWORD)out);
    } else {
        void **table = *(void ***)out;
        const BYTE *bytes = (const BYTE *)((POINTER_OF)table[3])(out);
        DWORD size = ((SIZE_OF)table[4])(out), i;
        line("size", size);
        for (i = 0; i < size && i < 2048; i++) {
            static const char digits[] = "0123456789abcdef";
            char two[3];
            two[0] = digits[bytes[i] >> 4];
            two[1] = digits[bytes[i] & 15];
            two[2] = 0;
            put(two);
        }
        put("\r\n");
        ((RELEASE_OF)table[2])(out);
    }
    made = 0;
}

static struct texture *source(const char *name, DWORD width, DWORD height, DWORD mips, DWORD format, DWORD pool) {
    void *texture = NULL;
    DWORD level, i;
    struct texture *t;
    put(name);
    put("\r\n");
    make_texture(device, width, height, mips, 0, format, pool, &texture, NULL);
    t = texture;
    for (level = 0; level < t->levels && level < LEVELS; level++) {
        for (i = 0; i < LEVEL_BYTES; i++) {
            t->bits[level][i] = (BYTE)(i * 37u + 11u + level * 5u);
        }
    }
    SetLastError(0);
    return t;
}

static void surface_case(const char *name, DWORD width, DWORD height, DWORD format, DWORD file_format, const long *rect) {
    struct texture *t = source(name, width, height, 1, format, POOL_MANAGED);
    void *out = (void *)0x11111111u;
    HRESULT hr = D3DXSaveSurfaceToFileInMemory(&out, file_format, &t->surface[0], NULL, rect);
    answered(hr, out);
}

static void texture_case(const char *name, DWORD width, DWORD height, DWORD mips, DWORD format, DWORD file_format) {
    struct texture *t = source(name, width, height, mips, format, POOL_MANAGED);
    void *out = (void *)0x11111111u;
    HRESULT hr = D3DXSaveTextureToFileInMemory(&out, file_format, t, NULL);
    answered(hr, out);
}

static void cases(void) {
    static const long inner[4] = {1, 0, 3, 2};
    static const long outside[4] = {0, 0, 4, 2};
    static const long empty[4] = {1, 1, 1, 1};
    static const DWORD files[] = {BMP, DIB, TGA, DDS};
    static const char *file_names[] = {"bmp", "dib", "tga", "dds"};
    static const DWORD formats[] = {A8R8G8B8, X8R8G8B8, R5G6B5, 24, 25, A4R4G4B4, 28, 50, 51, 31};
    static const char *format_names[] = {"a8r8g8b8", "x8r8g8b8", "r5g6b5", "x1r5g5b5", "a1r5g5b5", "a4r4g4b4", "a8", "l8", "a8l8", "a2b10g10r10"};
    DWORD f, i;
    for (f = 0; f < 4; f++) {
        for (i = 0; i < 10; i++) {
            put(file_names[f]);
            put(" ");
            surface_case(format_names[i], 3, 2, formats[i], files[f], NULL);
        }
        put(file_names[f]);
        put(" ");
        surface_case("rect", 3, 2, A8R8G8B8, files[f], inner);
        put(file_names[f]);
        put(" ");
        surface_case("dxt1", 4, 4, DXT1, files[f], NULL);
        put(file_names[f]);
        put(" ");
        texture_case("texture", 4, 4, 0, A8R8G8B8, files[f]);
    }
    surface_case("tga 565 wide", 7, 5, R5G6B5, TGA, NULL);
    surface_case("tga 1555 wide", 6, 5, 25, TGA, NULL);
    surface_case("tga 4444 wide", 5, 6, A4R4G4B4, TGA, NULL);
    surface_case("tga 1010102 wide", 7, 5, 31, TGA, NULL);
    surface_case("bmp wide", 5, 3, R5G6B5, BMP, NULL);
    texture_case("dds mips 565", 8, 4, 0, R5G6B5, DDS);
    texture_case("dds mips dxt1", 8, 8, 0, DXT1, DDS);
    texture_case("tga mips 565", 8, 4, 0, R5G6B5, TGA);
    {
        static const long full[4] = {0, 0, 3, 2};
        surface_case("rect full", 3, 2, A8R8G8B8, BMP, full);
    }
    surface_case("jpg", 3, 2, A8R8G8B8, JPG, NULL);
    surface_case("png", 3, 2, A8R8G8B8, PNG, NULL);
    surface_case("ppm", 3, 2, A8R8G8B8, PPM, NULL);
    surface_case("hdr", 3, 2, A8R8G8B8, HDR, NULL);
    surface_case("pfm", 3, 2, A8R8G8B8, PFM, NULL);
    surface_case("format 9", 3, 2, A8R8G8B8, 9, NULL);
    surface_case("rect outside", 3, 2, A8R8G8B8, BMP, outside);
    surface_case("rect empty", 3, 2, A8R8G8B8, BMP, empty);
    {
        void *out = (void *)0x11111111u;
        struct texture *t;
        HRESULT hr;
        put("null surface\r\n");
        SetLastError(0);
        hr = D3DXSaveSurfaceToFileInMemory(&out, BMP, NULL, NULL, NULL);
        answered(hr, out);
        put("null texture\r\n");
        out = (void *)0x11111111u;
        SetLastError(0);
        hr = D3DXSaveTextureToFileInMemory(&out, BMP, NULL, NULL);
        answered(hr, out);
        t = source("null out", 2, 2, 1, A8R8G8B8, POOL_MANAGED);
        answered(D3DXSaveSurfaceToFileInMemory(NULL, BMP, &t->surface[0], NULL, NULL), NULL);
    }
}

void entry(void) {
    setup("d3dxsave");
    objects();
    cases();
    put("d3dxsave: end\r\n");
    ExitProcess(42);
}
