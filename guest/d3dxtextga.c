/*
 * D3DXCreateTextureFromFileInMemoryEx (d3dx9_35.dll) が TGA から作るテクスチャの形式と画素と、返すパレット。
 *
 * 装置は d3dxtexfake.h、テクスチャと面は d3dxtexobject.h の自作の物。深さと種類と並ぶ向きを変え、索引の物は
 * P8 を受けない装置でも読む。
 */
#include "d3dxtexobject.h"
#include "d3dxtgas.h"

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

/* 透明度の桁が全て 0 の 16 bit と 32 bit の TGA と、一つだけ立つ 16 bit の TGA (2x2、テクスチャ)。 */
static const BYTE TGA16_CLEAR[] = {0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 16, 0, 1, 36, 2, 72, 3, 108, 229, 0};
static const BYTE TGA16_CLEAR1[] = {0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 16, 1, 1, 36, 2, 72, 3, 108, 229, 0};
static const BYTE TGA16_ONE[] = {0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 16, 0, 1, 36, 2, 200, 3, 108, 229, 0};
static const BYTE TGA32_CLEAR[] = {0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 32, 8, 1, 2, 3, 0, 4, 5, 6, 0, 7, 8, 9, 0, 10, 11, 12, 0};

static void all(void) {
    OF("bgr", TGA_BGR);
    OF("bgrtop", TGA_BGRTOP);
    OF("bgrright", TGA_BGRRIGHT);
    OF("bgra8", TGA_BGRA8);
    OF("bgra0", TGA_BGRA0);
    OF("w16", TGA_W16);
    OF("w16none", TGA_W16NONE);
    OF("w15", TGA_W15);
    OF("rle24", TGA_RLE24);
    OF("rle32", TGA_RLE32);
    OF("cross", TGA_CROSS);
    OF("gray", TGA_GRAY);
    OF("grayrle", TGA_GRAYRLE);
    OF("map24", TGA_MAP24);
    OF("map32", TGA_MAP32);
    OF("map16", TGA_MAP16);
    OF("mapfirst", TGA_MAPFIRST);
    OF("maprle", TGA_MAPRLE);
    OF("ident", TGA_IDENT);
    OF("cut", TGA_CUT);
    OF("cutrle", TGA_CUTRLE);
    OF("tga16clear", TGA16_CLEAR);
    OF("tga16one", TGA16_ONE);
    OF("tga32clear", TGA32_CLEAR);
    OF("tga16clear1", TGA16_CLEAR1);
    of("keyed", TGA_BGR, sizeof TGA_BGR, D, 1, 0, 0xff330221u);
}

void entry(void) {
    setup("d3dxtextga");
    objects();
    all();
    restricted = 1;
    refused[index_of(41)] = 1;
    refused[index_of(40)] = 1;
    put("no P8 A8P8\r\n");
    OF("map24", TGA_MAP24);
    OF("map32", TGA_MAP32);
    OF("map16", TGA_MAP16);
    put("d3dxtextga: end\r\n");
    ExitProcess(42);
}
