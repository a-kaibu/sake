/*
 * D3DXCreateTextureFromFileInMemoryEx (d3dx9_35.dll) が 1・4・16 ビットや上から並ぶ BMP、深さの浅い PNG から作る
 * テクスチャの形式と画素と、返すパレット。
 *
 * 装置は d3dxtexfake.h、テクスチャと面は d3dxtexobject.h の自作の物。全部の形式を受ける装置と、P8 と A8P8 と
 * 16 ビットの形式を受けない装置の二通りで読む。
 */
#include "d3dxtexobject.h"
#include "d3dxbmps.h"

IMPORT HRESULT WINAPI D3DXCreateTextureFromFileInMemoryEx(void *device, const void *data, DWORD size, DWORD width, DWORD height, DWORD mips,
    DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);

static void of(const char *name, const void *data, DWORD size) {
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
    hr = D3DXCreateTextureFromFileInMemoryEx(device, data, size, D, D, 1, 0, 0, POOL_MANAGED, D, D, 0, info, palette, &texture);
    values("info", info, 7);
    values("palette", palette, 18);
    ended(hr, texture);
}

#define OF(image) of(#image, image, sizeof image)

static void all(void) {
    OF(BMP1);
    OF(BMP4);
    OF(BMP4S);
    OF(BMP555);
    OF(BMP555F);
    OF(BMP565);
    OF(BMP1555);
    OF(BMP4444);
    OF(BMP24TOP);
    OF(BMP8TOP);
    OF(BMP32F);
    OF(BMP32V4);
    OF(BMP32V5);
    OF(BMP565V4);
    OF(BMP555V4);
    OF(BMP16V4);
    OF(BMP32XV4);
    OF(BMP32BGRV4);
    OF(BMPCORE24);
    OF(BMPCORE8);
    OF(BMPRLE8);
    OF(BMPRLE4);
    OF(PNGPAL1);
    OF(PNGPAL2);
    OF(PNGGRAY1);
    OF(PNGGRAY2);
    OF(PNGGRAY4);
    OF(PNGGRAY4T);
    OF(PNGGRAY4G);
    OF(PNGPAL2G);
}

void entry(void) {
    setup("d3dxtexbmp");
    objects();
    all();
    restricted = 1;
    refused[index_of(41)] = 1;
    refused[index_of(40)] = 1;
    refused[index_of(23)] = 1;
    refused[index_of(24)] = 1;
    refused[index_of(25)] = 1;
    put("no P8 A8P8 16 bit\r\n");
    all();
    put("d3dxtexbmp: end\r\n");
    ExitProcess(42);
}
