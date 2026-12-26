/*
 * D3DXCreateTextureFromFileInMemoryEx (d3dx9_35.dll) が 16 bit の PNG から作るテクスチャの形式と画素。
 *
 * 装置は d3dxtexfake.h、テクスチャと面は d3dxtexobject.h の自作の物。16 bit の形式を受ける装置と、
 * L16・A16B16G16R16・A2B10G10R10 の順に受けなくした装置と、形式を指定した読み込みで読む。
 */
#include "d3dxtexobject.h"
#include "d3dxwide.h"

IMPORT HRESULT WINAPI D3DXCreateTextureFromFileInMemoryEx(void *device, const void *data, DWORD size, DWORD width, DWORD height, DWORD mips,
    DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);

static void of(const char *name, const void *data, DWORD size, DWORD side, DWORD levels, DWORD format, DWORD key) {
    void *texture = (void *)0xAAAAAAAAu;
    DWORD info[7], i, palette[256];
    HRESULT hr;
    for (i = 0; i < 7; i++) {
        info[i] = 0xBBBBBBBBu;
    }
    for (i = 0; i < 256; i++) {
        palette[i] = 0xEEEEEEEEu;
    }
    put(name);
    put("\r\n");
    hr = D3DXCreateTextureFromFileInMemoryEx(device, data, size, side, side, levels, 0, format, POOL_MANAGED, D, D, key, info, palette, &texture);
    values("info", info, 7);
    values("palette", palette, 18);
    ended(hr, texture);
}

#define OF(label, image) of(label, image, sizeof image, D, 1, 0, 0)
#define AS(label, image, format) of(label, image, sizeof image, D, 1, format, 0)

static void all(void) {
    OF("gray", PNG_GRAY16);
    OF("rgb", PNG_RGB16);
    OF("gray alpha", PNG_GRAYA16);
    OF("rgba", PNG_RGBA16);
    OF("gray trns", PNG_GRAY16T);
    OF("rgb trns", PNG_RGB16T);
    OF("gray gamma", PNG_GRAY16G);
    OF("rgba gamma", PNG_RGBA16G);
}

void entry(void) {
    setup("d3dxtexwide");
    objects();
    all();
    of("rgb mips", PNG_RGB16, sizeof PNG_RGB16, D, 0, 0, 0);
    of("rgb shrink", PNG_RGB16, sizeof PNG_RGB16, 2, 1, 0, 0);
    of("gray shrink", PNG_GRAY16, sizeof PNG_GRAY16, 2, 1, 0, 0);
    of("gray keyed", PNG_GRAY16, sizeof PNG_GRAY16, D, 1, 0, 0xff808080u);
    of("rgb keyed", PNG_RGB16, sizeof PNG_RGB16, D, 1, 0, 0xff000180u);
    of("keyed half up", PNG_HALF_UP, sizeof PNG_HALF_UP, D, 1, 0, 0xff808080u);
    of("keyed half down", PNG_HALF_DOWN, sizeof PNG_HALF_DOWN, D, 1, 0, 0xff808080u);
    of("keyed near low", PNG_NEAR_LOW, sizeof PNG_NEAR_LOW, D, 1, 0, 0xff808080u);
    of("keyed near high", PNG_NEAR_HIGH, sizeof PNG_NEAR_HIGH, D, 1, 0, 0xff808080u);
    AS("gray as L8", PNG_GRAY16, 50);
    AS("gray as A8R8G8B8", PNG_GRAY16, 21);
    AS("rgb as A8R8G8B8", PNG_RGB16, 21);
    AS("rgb as R5G6B5", PNG_RGB16, 23);
    AS("rgba as A2B10G10R10", PNG_RGBA16, 31);
    AS("rgba as L16", PNG_RGBA16, 81);
    restricted = 1;
    refused[index_of(81)] = 1;
    refused[index_of(36)] = 1;
    put("no L16 A16B16G16R16\r\n");
    all();
    refused[index_of(31)] = 1;
    put("no A2B10G10R10\r\n");
    all();
    put("d3dxtexwide: end\r\n");
    ExitProcess(42);
}
