/*
 * D3DXCreateCubeTextureFromFileInMemory{,Ex} と D3DXCreateVolumeTextureFromFileInMemory{,Ex} (d3dx9_35.dll) が
 * DDS と一枚の画像から作るテクスチャの形式と段と画素。
 *
 * 装置は d3dxtexfake.h、テクスチャと面は d3dxcubeobject.h の自作の物。
 */
#include "d3dxcubeobject.h"
#include "d3dxddss.h"

IMPORT HRESULT WINAPI D3DXCreateCubeTextureFromFileInMemory(void *device, const void *data, DWORD size, void **texture);
IMPORT HRESULT WINAPI D3DXCreateCubeTextureFromFileInMemoryEx(void *device, const void *data, DWORD size, DWORD side, DWORD mips,
    DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);
IMPORT HRESULT WINAPI D3DXCreateVolumeTextureFromFileInMemory(void *device, const void *data, DWORD size, void **texture);
IMPORT HRESULT WINAPI D3DXCreateVolumeTextureFromFileInMemoryEx(void *device, const void *data, DWORD size, DWORD width, DWORD height,
    DWORD depth, DWORD mips, DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette,
    void **texture);

static DWORD info[7];

static void unsaid_info(const char *name) {
    DWORD i;
    for (i = 0; i < 7; i++) {
        info[i] = 0xBBBBBBBBu;
    }
    put(name);
    put("\r\n");
}

static void cube_of(const char *name, const void *data, DWORD size, DWORD edge, DWORD mips, DWORD format, DWORD mip_filter, DWORD key) {
    void *texture = (void *)0xAAAAAAAAu;
    HRESULT hr;
    unsaid_info(name);
    hr = D3DXCreateCubeTextureFromFileInMemoryEx(device, data, size, edge, mips, 0, format, POOL_MANAGED, D, mip_filter, key, info, NULL,
        &texture);
    values("info", info, 7);
    shaped_ended(hr, texture);
}

static void volume_of(const char *name, const void *data, DWORD size, DWORD edge, DWORD depth, DWORD mips, DWORD format, DWORD mip_filter,
    DWORD key) {
    void *texture = (void *)0xAAAAAAAAu;
    HRESULT hr;
    unsaid_info(name);
    hr = D3DXCreateVolumeTextureFromFileInMemoryEx(device, data, size, edge, edge, depth, mips, 0, format, POOL_MANAGED, D, mip_filter, key,
        info, NULL, &texture);
    values("info", info, 7);
    shaped_ended(hr, texture);
}

#define CUBE(label, image) cube_of(label, image, sizeof image, D, D, 0, D, 0)
#define VOLUME(label, image) volume_of(label, image, sizeof image, D, D, D, 0, D, 0)

static void plain(const char *name, const void *data, DWORD size) {
    void *texture = (void *)0xAAAAAAAAu;
    put(name);
    put(" cube\r\n");
    shaped_ended(D3DXCreateCubeTextureFromFileInMemory(device, data, size, &texture), texture);
    texture = (void *)0xAAAAAAAAu;
    put(name);
    put(" volume\r\n");
    shaped_ended(D3DXCreateVolumeTextureFromFileInMemory(device, data, size, &texture), texture);
}

#define PLAIN(label, image) plain(label, image, sizeof image)

static void all(void) {
    DWORD size;
    PLAIN("cube dds", DDS_CUBE);
    PLAIN("volume dds", DDS_VOLUME);
    PLAIN("flat dds", DDS_TWO);
    size = bitmap(4, 4, 32);
    plain("bmp", file, size);
    CUBE("cube", DDS_CUBE);
    cube_of("cube levels1", DDS_CUBE, sizeof DDS_CUBE, D, 1, 0, D, 0);
    cube_of("cube levels0", DDS_CUBE, sizeof DDS_CUBE, D, 0, 0, D, 0);
    cube_of("cube half", DDS_CUBE, sizeof DDS_CUBE, 2, D, 0, D, 0);
    cube_of("cube double", DDS_CUBE, sizeof DDS_CUBE, 8, D, 0, D, 0);
    cube_of("cube tox8", DDS_CUBE, sizeof DDS_CUBE, D, D, X8R8G8B8, D, 0);
    cube_of("cube keyed", DDS_CUBE, sizeof DDS_CUBE, D, D, 0, D, 0xff912203u);
    cube_of("cube fromfile", DDS_CUBE, sizeof DDS_CUBE, FROM_FILE, FROM_FILE, 0, D, 0);
    VOLUME("volume", DDS_VOLUME);
    volume_of("volume levels1", DDS_VOLUME, sizeof DDS_VOLUME, D, D, 1, 0, D, 0);
    volume_of("volume half", DDS_VOLUME, sizeof DDS_VOLUME, 2, D, D, 0, D, 0);
    volume_of("volume deep", DDS_VOLUME, sizeof DDS_VOLUME, D, 4, D, 0, D, 0);
    volume_of("volume flat", DDS_VOLUME, sizeof DDS_VOLUME, D, 1, D, 0, D, 0);
    volume_of("volume tox8", DDS_VOLUME, sizeof DDS_VOLUME, D, D, D, X8R8G8B8, D, 0);
    volume_of("volume fromfile", DDS_VOLUME, sizeof DDS_VOLUME, FROM_FILE, FROM_FILE, FROM_FILE, 0, D, 0);
}

void entry(void) {
    setup("d3dxtexcube");
    shaped_objects();
    all();
    put("d3dxtexcube: end\r\n");
    ExitProcess(42);
}
