/*
 * D3DXCreateTextureFromFileInMemoryEx (d3dx9_35.dll) が DDS から作るテクスチャの形式と段と画素。
 *
 * 装置は d3dxtexfake.h、テクスチャと面は d3dxtexobject.h の自作の物。段の数の頼み方、大きさと形式の変え方、
 * 上の段を飛ばす旗を変える。
 */
#include "d3dxtexobject.h"
#include "d3dxddss.h"

IMPORT HRESULT WINAPI D3DXCreateTextureFromFileInMemoryEx(void *device, const void *data, DWORD size, DWORD width, DWORD height, DWORD mips,
    DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);

static void of(const char *name, const void *data, DWORD size, DWORD side, DWORD levels, DWORD format, DWORD mip_filter, DWORD key) {
    void *texture = (void *)0xAAAAAAAAu;
    DWORD info[7], i;
    HRESULT hr;
    for (i = 0; i < 7; i++) {
        info[i] = 0xBBBBBBBBu;
    }
    put(name);
    put("\r\n");
    hr = D3DXCreateTextureFromFileInMemoryEx(device, data, size, side, side, levels, 0, format, POOL_MANAGED, D, mip_filter, key, info, NULL, &texture);
    values("info", info, 7);
    ended(hr, texture);
}

#define OF(label, image) of(label, image, sizeof image, D, D, 0, D, 0)

static void all(void) {
    OF("one", DDS_ONE);
    OF("full", DDS_FULL);
    OF("two", DDS_TWO);
    OF("x8", DDS_X8);
    OF("r565", DDS_R565);
    OF("a1555", DDS_A1555);
    OF("a4444", DDS_A4444);
    OF("r888", DDS_R888);
    OF("l8", DDS_L8);
    OF("a8l8", DDS_A8L8);
    OF("abgr", DDS_ABGR);
    OF("npot", DDS_NPOT);
    OF("dxt1", DDS_DXT1);
    OF("dxt3", DDS_DXT3);
    OF("dxt5", DDS_DXT5);
    OF("dxtodd", DDS_DXTODD);
    OF("cube", DDS_CUBE);
    OF("volume", DDS_VOLUME);
    OF("short", DDS_SHORT);
    OF("more", DDS_MORE);
    of("fromfile", DDS_TWO, sizeof DDS_TWO, FROM_FILE, FROM_FILE, 0, D, 0);
    of("levels0", DDS_TWO, sizeof DDS_TWO, D, 0, 0, D, 0);
    of("levels1", DDS_FULL, sizeof DDS_FULL, D, 1, 0, D, 0);
    of("levels2", DDS_FULL, sizeof DDS_FULL, D, 2, 0, D, 0);
    of("half", DDS_FULL, sizeof DDS_FULL, 2, D, 0, D, 0);
    of("double", DDS_TWO, sizeof DDS_TWO, 8, D, 0, D, 0);
    of("tox8", DDS_FULL, sizeof DDS_FULL, D, D, X8R8G8B8, D, 0);
    of("skip", DDS_FULL, sizeof DDS_FULL, D, D, 0, 1u << 26 | BOX, 0);
    of("skiptwo", DDS_DXT1, sizeof DDS_DXT1, D, D, 0, 2u << 26 | BOX, 0);
    of("point", DDS_TWO, sizeof DDS_TWO, D, D, 0, POINT, 0);
    of("keyed", DDS_FULL, sizeof DDS_FULL, D, D, 0, D, 0xff912203u);
    of("decoded", DDS_DXT1, sizeof DDS_DXT1, D, D, A8R8G8B8, D, 0);
}

void entry(void) {
    setup("d3dxtexdds");
    objects();
    all();
    put("d3dxtexdds: end\r\n");
    ExitProcess(42);
}
