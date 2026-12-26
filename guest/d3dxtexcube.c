/*
 * D3DXCreateCubeTextureFromFileInMemory{,Ex} と D3DXCreateVolumeTextureFromFileInMemory{,Ex} (d3dx9_35.dll) が
 * DDS と一枚の画像から作るテクスチャの形式と段と画素。
 *
 * 装置は d3dxtexfake.h、テクスチャと面は d3dxcubeobject.h の自作の物。
 */
#include "d3dxcubeobject.h"
#include "d3dxddss.h"
#include "d3dxcubeddss.h"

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

/* 立体の大きさの変え方とフィルタ。 */
static void filtered(const char *name, DWORD edge, DWORD depth, DWORD filter) {
    void *texture = (void *)0xAAAAAAAAu;
    HRESULT hr;
    unsaid_info(name);
    hr = D3DXCreateVolumeTextureFromFileInMemoryEx(device, DDS_VOLUME_MIPS, sizeof DDS_VOLUME_MIPS, edge, edge, depth, 1, 0, 0, POOL_MANAGED,
        filter, D, 0, info, NULL, &texture);
    values("info", info, 7);
    shaped_ended(hr, texture);
}

/* 立方体の面の端の扱いとフィルタ。 */
static void edged(const char *name, DWORD edge, DWORD filter) {
    void *texture = (void *)0xAAAAAAAAu;
    HRESULT hr;
    unsaid_info(name);
    hr = D3DXCreateCubeTextureFromFileInMemoryEx(device, DDS_CUBE, sizeof DDS_CUBE, edge, 1, 0, 0, POOL_MANAGED, filter, D, 0, info, NULL,
        &texture);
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

/* 段のある DDS の、段の頼み方と大きさの変え方。 */
static void levels(void) {
    CUBE("cube mips", DDS_CUBE_MIPS);
    cube_of("cube mips levels0", DDS_CUBE_MIPS, sizeof DDS_CUBE_MIPS, D, 0, 0, D, 0);
    cube_of("cube mips levels2", DDS_CUBE_MIPS, sizeof DDS_CUBE_MIPS, D, 2, 0, D, 0);
    cube_of("cube mips half", DDS_CUBE_MIPS, sizeof DDS_CUBE_MIPS, 2, D, 0, D, 0);
    cube_of("cube mips skip", DDS_CUBE_MIPS, sizeof DDS_CUBE_MIPS, D, D, 0, 1u << 26 | BOX, 0);
    cube_of("cube mips fromfile", DDS_CUBE_MIPS, sizeof DDS_CUBE_MIPS, FROM_FILE, FROM_FILE, 0, D, 0);
    cube_of("cube built", DDS_CUBE, sizeof DDS_CUBE, D, 0, 0, D, 0);
    VOLUME("volume mips", DDS_VOLUME_MIPS);
    volume_of("volume mips levels0", DDS_VOLUME_MIPS, sizeof DDS_VOLUME_MIPS, D, D, 0, 0, D, 0);
    volume_of("volume mips levels2", DDS_VOLUME_MIPS, sizeof DDS_VOLUME_MIPS, D, D, 2, 0, D, 0);
    volume_of("volume mips half", DDS_VOLUME_MIPS, sizeof DDS_VOLUME_MIPS, 2, 2, D, 0, D, 0);
    volume_of("volume mips skip", DDS_VOLUME_MIPS, sizeof DDS_VOLUME_MIPS, D, D, D, 0, 1u << 26 | BOX, 0);
    volume_of("volume mips fromfile", DDS_VOLUME_MIPS, sizeof DDS_VOLUME_MIPS, FROM_FILE, FROM_FILE, FROM_FILE, 0, D, 0);
    volume_of("volume built", DDS_VOLUME, sizeof DDS_VOLUME, D, D, 0, 0, D, 0);
    volume_of("volume point", DDS_VOLUME_MIPS, sizeof DDS_VOLUME_MIPS, 2, 2, 1, 0, D, 0);
    volume_of("volume box", DDS_VOLUME_MIPS, sizeof DDS_VOLUME_MIPS, 8, 8, 1, 0, D, 0);
    cube_of("cube from flat", DDS_TWO, sizeof DDS_TWO, D, D, 0, D, 0);
    cube_of("cube from volume", DDS_VOLUME, sizeof DDS_VOLUME, D, D, 0, D, 0);
    cube_of("cube mips double", DDS_CUBE_MIPS, sizeof DDS_CUBE_MIPS, 8, 0, 0, D, 0);
    volume_of("volume mips double", DDS_VOLUME_MIPS, sizeof DDS_VOLUME_MIPS, 8, 4, 0, 0, D, 0);
    edged("cube edged linear", 2, 3);
    edged("cube edged triangle", 2, 4);
    edged("cube edged dithered", 2, 4 | 0x80000u);
    edged("cube edged wide linear", 8, 3);
    edged("cube edged wide triangle", 8, 4);
    edged("cube edged wide point", 8, 2);
    filtered("filtered none", 3, 3, 1);
    filtered("filtered point", 3, 3, 2);
    filtered("filtered triangle dithered", 3, 3, 4 | 0x80000u);
    filtered("filtered halved box", 2, 2, 5);
    filtered("filtered halved box dithered", 2, 2, 5 | 0x80000u);
}

void entry(void) {
    setup("d3dxtexcube");
    shaped_objects();
    all();
    /* 立方体と立体の段を作れる装置。 */
    caps[TEXTURE_CAPS] = 0x1E800u;
    put("mip caps\r\n");
    all();
    levels();
    put("d3dxtexcube: end\r\n");
    ExitProcess(42);
}
