/*
 * D3DXCreateTextureFromFileInMemoryEx (d3dx9_35.dll) がパレットの PNG から作るテクスチャの形式と画素と、返すパレット。
 *
 * 装置は d3dxtexfake.h、テクスチャと面は d3dxtexobject.h の自作の物。P8 を受ける装置、P8 を受けない装置、
 * P8 と A8P8 を受けない装置の三通りで読む。
 */
#include "d3dxtexobject.h"
#include "d3dxpalettes.h"

IMPORT HRESULT WINAPI D3DXCreateTextureFromFileInMemoryEx(void *device, const void *data, DWORD size, DWORD width, DWORD height, DWORD mips,
    DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);

static void of(const char *name, const void *data, DWORD size, DWORD side, DWORD levels, DWORD key) {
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
    hr = D3DXCreateTextureFromFileInMemoryEx(device, data, size, side, side, levels, 0, 0, POOL_MANAGED, D, D, key, info, palette, &texture);
    values("info", info, 7);
    values("palette", palette, 18);
    ended(hr, texture);
}

#define OF(label, image) of(label, image, sizeof image, D, 1, 0)

static void all(int resized) {
    OF("pal", PNG_PAL);
    OF("pal trns", PNG_PALT);
    OF("pal 4 bit", PNG_PAL4);
    OF("pal short", PNG_PALS);
    OF("pal gamma", PNG_PALG);
    OF("pal twins", PNG_TWIN);
    of("pal keyed", PNG_PAL, sizeof PNG_PAL, D, 1, 0xff11f608u);
    if (!resized)
        return;
    of("pal mips", PNG_PAL, sizeof PNG_PAL, D, 0, 0);
    of("pal shrink", PNG_PALT, sizeof PNG_PALT, 2, 1, 0);
}

void entry(void) {
    setup("d3dxtexpal");
    objects();
    all(0);
    restricted = 1;
    refused[index_of(41)] = 1;
    put("no P8\r\n");
    all(0);
    refused[index_of(40)] = 1;
    put("no A8P8\r\n");
    all(1);
    put("d3dxtexpal: end\r\n");
    ExitProcess(42);
}
