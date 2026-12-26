/*
 * D3DXCreateTextureFromFileInMemoryEx (d3dx9_35.dll) が PNG の色の種類ごとに選ぶ形式と書く画素。
 *
 * 装置は d3dxtexfake.h、テクスチャと面は d3dxtexobject.h の自作の物。装置の残りの方法 (パレットの設定など) は呼ばれれば番号を書く。
 * どの形式も受ける装置と、P8・L8・A8L8・L16・A16B16G16R16 を受けない装置の二通りで読む。
 */
#include "d3dxtexobject.h"
#include "d3dxpngs.h"

IMPORT HRESULT WINAPI D3DXCreateTextureFromFileInMemoryEx(void *device, const void *data, DWORD size, DWORD width, DWORD height, DWORD mips,
    DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);

static HRESULT WINAPI set_palette(void *self, DWORD number, const BYTE *entries) {
    DWORD i;
    (void)self;
    put("SetPaletteEntries ");
    put_hex(number);
    for (i = 0; i < 16; i++) {
        put(" ");
        put_hex(((const DWORD *)entries)[i]);
    }
    put("\r\n");
    return 0;
}

static HRESULT WINAPI use_palette(void *self, DWORD number) {
    (void)self;
    values("SetCurrentTexturePalette", &number, 1);
    return 0;
}

static void of(const char *name, const void *data, DWORD size, DWORD key) {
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
    hr = D3DXCreateTextureFromFileInMemoryEx(device, data, size, D, D, 1, 0, 0, POOL_MANAGED, D, D, key, info, palette, &texture);
    values("info", info, 7);
    values("palette", palette, 18);
    ended(hr, texture);
}

#define OF(label, image) of(label, image, sizeof image, 0)

static void all(void) {
    OF("rgb", PNG_RGB);
    OF("rgba", PNG_RGBA);
    OF("gray", PNG_GRAY);
    OF("graya", PNG_GRAYA);
    OF("pal", PNG_PAL);
    OF("pal trns", PNG_PALT);
    OF("rgb trns", PNG_RGBT);
    OF("gray trns", PNG_GRAYT);
    OF("gray16", PNG_GRAY16);
    OF("rgb16", PNG_RGB16);
    OF("gamma", PNG_GAMMA);
}

void entry(void) {
    static const DWORD PICKED[] = {41, 50, 51, 81, 36};
    DWORD i, size;
    setup("d3dxtexpng");
    objects();
    table[71] = (void *)set_palette;
    table[73] = (void *)use_palette;
    all();
    of("rgb keyed", PNG_RGB, sizeof PNG_RGB, 0xff03050fu);
    of("rgb keyed hit", PNG_RGB, sizeof PNG_RGB, 0xff030507u);
    of("gray keyed", PNG_GRAY, sizeof PNG_GRAY, 0xff020202u);
    of("rgba keyed", PNG_RGBA, sizeof PNG_RGBA, 0x00030507u);
    OF("gamma 45455", PNG_G45);
    OF("gamma 50000", PNG_G50);
    OF("gamma 220000", PNG_G220);
    OF("srgb", PNG_SRGB);
    OF("gamma gray", PNG_GRAYG);
    OF("gamma rgba", PNG_RGBAG);
    OF("interlaced", PNG_WOVEN);
    OF("short rows", PNG_SHORT);
    OF("cut stream", PNG_CUTZ);
    OF("bad stream", PNG_BADZ);
    OF("bad sum", PNG_NOSUM);
    OF("bad filter", PNG_FILTER5);
    size = bitmap(4, 4, 24);
    of("bmp palette", file, size, 0);
    of("bmp keyed", file, size, 0xff030201u);
    restricted = 1;
    for (i = 0; i < sizeof PICKED / sizeof PICKED[0]; i++) {
        refused[index_of(PICKED[i])] = 1;
    }
    put("restricted\r\n");
    all();
    put("d3dxtexpng: end\r\n");
    ExitProcess(42);
}
