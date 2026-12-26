/*
 * D3DXCreateTextureFromFileInMemoryEx (d3dx9_35.dll) が JPEG から作るテクスチャの形式と画素。
 *
 * 装置は d3dxtexfake.h、テクスチャと面は d3dxtexobject.h の自作の物。画像の大きさのまま読み、色の間引き (4:4:4、
 * 4:2:2、4:2:0)、奇数の大きさ、段階的、灰色、CMYK、途中で切れた物を読む。
 */
#include "d3dxtexobject.h"
#include "d3dxjpegs.h"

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

#define OF(label, image) of(label, image, sizeof image, NONPOW2, 1, 0, 0)

void entry(void) {
    setup("d3dxtexjpeg");
    objects();
    OF("444", JPG_C444);
    OF("420", JPG_C420);
    OF("422", JPG_C422);
    OF("odd 420", JPG_ODD420);
    OF("low quality", JPG_LOW);
    OF("progressive", JPG_PROG);
    OF("gray", JPG_GRAY);
    OF("cmyk", JPG_CMYK);
    OF("cut", JPG_CUT);
    of("420 as R5G6B5", JPG_C420, sizeof JPG_C420, NONPOW2, 1, 23, 0);
    of("420 keyed", JPG_C444, sizeof JPG_C444, NONPOW2, 1, 0, 0xff000000u);
    put("d3dxtexjpeg: end\r\n");
    ExitProcess(42);
}
