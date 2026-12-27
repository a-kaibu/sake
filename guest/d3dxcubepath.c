/*
 * D3DXCreate{Cube,Volume}TextureFromFile{,Ex}{A,W} と FromResource{,Ex}{A,W} (d3dx9_35.dll) がファイルと資源から
 * 装置とテクスチャに何を呼び、失敗で何を返すか。
 *
 * 装置は d3dxtexfake.h、テクスチャと面は d3dxcubeobject.h の自作の物。失敗は答えと GetLastError を書く。
 */
#include "d3dxcubeobject.h"
#include "d3dxddss.h"

IMPORT HRESULT WINAPI D3DXCreateCubeTextureFromFileA(void *device, const char *path, void **texture);
IMPORT HRESULT WINAPI D3DXCreateCubeTextureFromFileExA(void *device, const char *path, DWORD edge, DWORD mips, DWORD usage,
    DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);
IMPORT HRESULT WINAPI D3DXCreateCubeTextureFromResourceA(void *device, void *module, const char *name, void **texture);
IMPORT HRESULT WINAPI D3DXCreateCubeTextureFromResourceExA(void *device, void *module, const char *name, DWORD edge, DWORD mips,
    DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);
IMPORT HRESULT WINAPI D3DXCreateCubeTextureFromFileW(void *device, const unsigned short *path, void **texture);
IMPORT HRESULT WINAPI D3DXCreateCubeTextureFromFileExW(void *device, const unsigned short *path, DWORD edge, DWORD mips, DWORD usage,
    DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);
IMPORT HRESULT WINAPI D3DXCreateCubeTextureFromResourceW(void *device, void *module, const unsigned short *name, void **texture);
IMPORT HRESULT WINAPI D3DXCreateCubeTextureFromResourceExW(void *device, void *module, const unsigned short *name, DWORD edge, DWORD mips,
    DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);
IMPORT HRESULT WINAPI D3DXCreateVolumeTextureFromFileA(void *device, const char *path, void **texture);
IMPORT HRESULT WINAPI D3DXCreateVolumeTextureFromFileExA(void *device, const char *path, DWORD width, DWORD height, DWORD depth, DWORD mips, DWORD usage,
    DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);
IMPORT HRESULT WINAPI D3DXCreateVolumeTextureFromResourceA(void *device, void *module, const char *name, void **texture);
IMPORT HRESULT WINAPI D3DXCreateVolumeTextureFromResourceExA(void *device, void *module, const char *name, DWORD width, DWORD height, DWORD depth, DWORD mips,
    DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);
IMPORT HRESULT WINAPI D3DXCreateVolumeTextureFromFileW(void *device, const unsigned short *path, void **texture);
IMPORT HRESULT WINAPI D3DXCreateVolumeTextureFromFileExW(void *device, const unsigned short *path, DWORD width, DWORD height, DWORD depth, DWORD mips, DWORD usage,
    DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);
IMPORT HRESULT WINAPI D3DXCreateVolumeTextureFromResourceW(void *device, void *module, const unsigned short *name, void **texture);
IMPORT HRESULT WINAPI D3DXCreateVolumeTextureFromResourceExW(void *device, void *module, const unsigned short *name, DWORD width, DWORD height, DWORD depth, DWORD mips,
    DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);

IMPORT void *WINAPI GetModuleHandleA(const char *name);

static const char CUBE_FILE[] = "sake_cube.dds", VOLUME_FILE[] = "sake_volume.dds", JUNK_FILE[] = "sake_cube_junk.dds";
static const unsigned short CUBE_FILE_W[] = {'s', 'a', 'k', 'e', '_', 'c', 'u', 'b', 'e', '.', 'd', 'd', 's', 0};
static const unsigned short VOLUME_FILE_W[] = {'s', 'a', 'k', 'e', '_', 'v', 'o', 'l', 'u', 'm', 'e', '.', 'd', 'd', 's', 0};
static const unsigned short MISSING_W[] = {'n', 'o', 'n', 'e', 0};
static const unsigned short CUBE_W[] = {'C', 'U', 'B', 'E', 0};
static const unsigned short VOLUME_W[] = {'V', 'O', 'L', 'U', 'M', 'E', 0};

static DWORD info[7];

static void write(const char *path, const void *data, DWORD size) {
    HANDLE handle = CreateFileA(path, 0x40000000, 0, NULL, 2, 0x80, NULL);
    DWORD written;
    WriteFile(handle, data, size, &written, NULL);
    CloseHandle(handle);
}

static void begun(const char *name) {
    DWORD i;
    for (i = 0; i < 7; i++) {
        info[i] = 0xBBBBBBBBu;
    }
    put(name);
    put("\r\n");
    SetLastError(0);
}

static void last(HRESULT hr, const void *texture) {
    line("error", GetLastError());
    shaped_ended(hr, texture);
}

#define OF(call, name, ...) do { void *texture = (void *)0xAAAAAAAAu; HRESULT hr; begun(name); hr = call(__VA_ARGS__, &texture); last(hr, texture); } while (0)
#define ASKED(call, name, ...) do { void *texture = (void *)0xAAAAAAAAu; HRESULT hr; begun(name); hr = call(__VA_ARGS__, info, NULL, &texture); values("info", info, 7); last(hr, texture); } while (0)

/* 一辺 2、段 1、R5G6B5 へ頼む引数。 */
#define CUBE_WISH 2, 1, 0, R5G6B5, POOL_MANAGED, D, D, 0
#define VOLUME_WISH 2, 2, 1, 1, 0, R5G6B5, POOL_MANAGED, D, D, 0

static void files(void) {
    OF(D3DXCreateCubeTextureFromFileA, "cube file a", device, CUBE_FILE);
    OF(D3DXCreateCubeTextureFromFileW, "cube file w", device, CUBE_FILE_W);
    OF(D3DXCreateVolumeTextureFromFileA, "volume file a", device, VOLUME_FILE);
    OF(D3DXCreateVolumeTextureFromFileW, "volume file w", device, VOLUME_FILE_W);
    ASKED(D3DXCreateCubeTextureFromFileExA, "cube file ex a", device, CUBE_FILE, CUBE_WISH);
    ASKED(D3DXCreateCubeTextureFromFileExW, "cube file ex w", device, CUBE_FILE_W, CUBE_WISH);
    ASKED(D3DXCreateVolumeTextureFromFileExA, "volume file ex a", device, VOLUME_FILE, VOLUME_WISH);
    ASKED(D3DXCreateVolumeTextureFromFileExW, "volume file ex w", device, VOLUME_FILE_W, VOLUME_WISH);
}

static void file_failures(void) {
    OF(D3DXCreateCubeTextureFromFileA, "cube missing", device, "none");
    OF(D3DXCreateCubeTextureFromFileA, "cube null path", device, NULL);
    OF(D3DXCreateCubeTextureFromFileA, "cube nameless", device, "");
    OF(D3DXCreateCubeTextureFromFileA, "cube null device", NULL, CUBE_FILE);
    OF(D3DXCreateCubeTextureFromFileA, "cube null device missing", NULL, "none");
    OF(D3DXCreateCubeTextureFromFileA, "cube junk", device, JUNK_FILE);
    OF(D3DXCreateCubeTextureFromFileA, "cube from volume file", device, VOLUME_FILE);
    OF(D3DXCreateVolumeTextureFromFileW, "volume missing", device, MISSING_W);
    OF(D3DXCreateVolumeTextureFromFileW, "volume null path", device, NULL);
    OF(D3DXCreateVolumeTextureFromFileW, "volume null device", NULL, VOLUME_FILE_W);
    ASKED(D3DXCreateCubeTextureFromFileExA, "cube ex missing", device, "none", CUBE_WISH);
    ASKED(D3DXCreateVolumeTextureFromFileExW, "volume ex missing", device, MISSING_W, VOLUME_WISH);
    ASKED(D3DXCreateCubeTextureFromFileExA, "cube ex null path", device, NULL, CUBE_WISH);
}

static void resources(void) {
    void *module = GetModuleHandleA(NULL);
    OF(D3DXCreateCubeTextureFromResourceA, "cube resource a", device, NULL, "CUBE");
    OF(D3DXCreateCubeTextureFromResourceW, "cube resource w", device, module, CUBE_W);
    OF(D3DXCreateVolumeTextureFromResourceA, "volume resource a", device, NULL, "VOLUME");
    OF(D3DXCreateVolumeTextureFromResourceW, "volume resource w", device, module, VOLUME_W);
    ASKED(D3DXCreateCubeTextureFromResourceExA, "cube resource ex a", device, NULL, "CUBE", CUBE_WISH);
    ASKED(D3DXCreateCubeTextureFromResourceExW, "cube resource ex w", device, NULL, CUBE_W, CUBE_WISH);
    ASKED(D3DXCreateVolumeTextureFromResourceExA, "volume resource ex a", device, NULL, "VOLUME", VOLUME_WISH);
    ASKED(D3DXCreateVolumeTextureFromResourceExW, "volume resource ex w", device, NULL, VOLUME_W, VOLUME_WISH);
    OF(D3DXCreateCubeTextureFromResourceA, "cube resource id", device, NULL, (const char *)7);
    OF(D3DXCreateCubeTextureFromResourceA, "cube resource bitmap", device, NULL, "FLAT");
    OF(D3DXCreateVolumeTextureFromResourceA, "volume resource bitmap", device, NULL, "FLAT");
    OF(D3DXCreateCubeTextureFromResourceA, "cube resource missing", device, NULL, "NONE");
    OF(D3DXCreateCubeTextureFromResourceA, "cube resource null name", device, NULL, NULL);
    OF(D3DXCreateCubeTextureFromResourceA, "cube resource null device", NULL, NULL, "CUBE");
    OF(D3DXCreateCubeTextureFromResourceA, "cube resource null device missing", NULL, NULL, "NONE");
    ASKED(D3DXCreateVolumeTextureFromResourceExA, "volume resource ex missing", device, NULL, "NONE", VOLUME_WISH);
}

void entry(void) {
    setup("d3dxcubepath");
    shaped_objects();
    write(CUBE_FILE, DDS_CUBE, sizeof DDS_CUBE);
    write(VOLUME_FILE, DDS_VOLUME, sizeof DDS_VOLUME);
    write(JUNK_FILE, "junk junk junk", 14);
    files();
    file_failures();
    resources();
    DeleteFileA(CUBE_FILE);
    DeleteFileA(VOLUME_FILE);
    DeleteFileA(JUNK_FILE);
    put("d3dxcubepath: end\r\n");
    ExitProcess(42);
}
