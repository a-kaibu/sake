/*
 * D3DXCreateTextureFromFile{A,W}{,Ex} (d3dx9_35.dll) がファイルを開いてから装置とテクスチャに何を呼び、失敗で何を返すか。
 *
 * 装置は d3dxtexfake.h、テクスチャと面は d3dxtexobject.h の自作の物。失敗は答えと GetLastError を書く。
 */
#include "d3dxtexobject.h"

IMPORT HRESULT WINAPI D3DXCreateTextureFromFileInMemory(void *device, const void *data, DWORD size, void **texture);
IMPORT HRESULT WINAPI D3DXCreateCubeTexture(void *device, DWORD edge, DWORD mips, DWORD usage, DWORD format, DWORD pool, void **texture);
IMPORT HRESULT WINAPI D3DXCreateVolumeTexture(void *device, DWORD width, DWORD height, DWORD depth, DWORD mips, DWORD usage, DWORD format, DWORD pool,
    void **texture);
IMPORT HRESULT WINAPI D3DXCreateTextureFromFileA(void *device, const char *path, void **texture);
IMPORT HRESULT WINAPI D3DXCreateTextureFromFileW(void *device, const unsigned short *path, void **texture);
IMPORT HRESULT WINAPI D3DXCreateTextureFromFileExA(void *device, const char *path, DWORD width, DWORD height, DWORD mips, DWORD usage,
    DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);
IMPORT HRESULT WINAPI D3DXCreateTextureFromFileExW(void *device, const unsigned short *path, DWORD width, DWORD height, DWORD mips, DWORD usage,
    DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);

static const char PICTURE[] = "sake_tex.bmp", JUNK[] = "sake_tex_junk.bmp", EMPTY[] = "sake_tex_empty.bmp", CUT[] = "sake_tex_cut.bmp";
static const unsigned short PICTURE_W[] = {'s', 'a', 'k', 'e', '_', 't', 'e', 'x', '.', 'b', 'm', 'p', 0};
static const unsigned short MISSING_W[] = {'n', 'o', 'n', 'e', 0};
static const unsigned short EMPTY_W[] = {0};

static void write(const char *path, const void *data, DWORD size) {
    HANDLE handle = CreateFileA(path, 0x40000000, 0, NULL, 2, 0x80, NULL);
    DWORD written;
    WriteFile(handle, data, size, &written, NULL);
    CloseHandle(handle);
}

static void last(HRESULT hr, const void *texture) {
    line("error", GetLastError());
    ended(hr, texture);
}

static void of_a(const char *name, void *given, const char *path) {
    void *texture = (void *)0xAAAAAAAAu;
    HRESULT hr;
    put(name);
    put("\r\n");
    SetLastError(0);
    hr = D3DXCreateTextureFromFileA(given, path, &texture);
    last(hr, texture);
}

static void of_w(const char *name, void *given, const unsigned short *path) {
    void *texture = (void *)0xAAAAAAAAu;
    HRESULT hr;
    put(name);
    put("\r\n");
    SetLastError(0);
    hr = D3DXCreateTextureFromFileW(given, path, &texture);
    last(hr, texture);
}

/* 2x2 の R5G6B5 へ縮めるように頼む。wide なら W の版。 */
static void extended_(const char *name, void *given, const char *path, const unsigned short *wide, DWORD pool) {
    void *texture = (void *)0xAAAAAAAAu;
    DWORD info[7], i;
    HRESULT hr;
    for (i = 0; i < 7; i++) {
        info[i] = 0xBBBBBBBBu;
    }
    put(name);
    put("\r\n");
    SetLastError(0);
    hr = wide == NULL
        ? D3DXCreateTextureFromFileExA(given, path, 2, 2, 1, 0, R5G6B5, pool, D, D, 0, info, NULL, &texture)
        : D3DXCreateTextureFromFileExW(given, wide, 2, 2, 1, 0, R5G6B5, pool, D, D, 0, info, NULL, &texture);
    values("info", info, 7);
    last(hr, texture);
}

static void cases(void) {
    of_a("a", device, PICTURE);
    of_w("w", device, PICTURE_W);
    extended_("ex a", device, PICTURE, NULL, POOL_MANAGED);
    extended_("ex w", device, NULL, PICTURE_W, POOL_MANAGED);
    extended_("ex a default pool", device, PICTURE, NULL, POOL_DEFAULT);
    extended = 1;
    of_a("ex device a", device, PICTURE);
    extended = 0;
}

/* 立方体と立体の CreateCubeTexture と CreateVolumeTexture。呼ばれたことだけを書いて断る。 */
static HRESULT WINAPI make_cube(void *self, DWORD edge, DWORD mips, DWORD usage, DWORD format, DWORD pool, void **texture, void *shared) {
    (void)self, (void)edge, (void)mips, (void)usage, (void)format, (void)pool, (void)texture, (void)shared;
    put("CreateCubeTexture\r\n");
    return (HRESULT)0x8876017C;
}

static HRESULT WINAPI make_volume(void *self, DWORD width, DWORD height, DWORD depth, DWORD mips, DWORD usage, DWORD format, DWORD pool, void **texture,
    void *shared) {
    (void)self, (void)width, (void)height, (void)depth, (void)mips, (void)usage, (void)format, (void)pool, (void)texture, (void)shared;
    put("CreateVolumeTexture\r\n");
    return (HRESULT)0x8876017C;
}

/* ファイルを使わない版と、テクスチャを作る関数と調べる関数が残す GetLastError。 */
static void errors(const void *data, DWORD size) {
    void *texture = (void *)0xAAAAAAAAu;
    DWORD width = 4, height = 4, depth = 4, mips = 1, format = A8R8G8B8;
    HRESULT hr;
    put("memory\r\n");
    SetLastError(0);
    hr = D3DXCreateTextureFromFileInMemory(device, data, size, &texture);
    last(hr, texture);
    put("memory junk\r\n");
    texture = (void *)0xAAAAAAAAu;
    SetLastError(0);
    hr = D3DXCreateTextureFromFileInMemory(device, "junk junk junk", 14, &texture);
    last(hr, texture);
    put("plain texture\r\n");
    texture = (void *)0xAAAAAAAAu;
    SetLastError(0);
    hr = D3DXCreateTexture(device, 4, 4, 1, 0, A8R8G8B8, POOL_MANAGED, &texture);
    last(hr, texture);
    table[24] = (void *)make_volume;
    table[25] = (void *)make_cube;
    caps[TEXTURE_CAPS] |= 0x800u | 0x2000u;
    put("check texture\r\n");
    SetLastError(0);
    hr = D3DXCheckTextureRequirements(device, &width, &height, &mips, 0, &format, POOL_MANAGED);
    line("error", GetLastError());
    line("=", (DWORD)hr);
    put("cube\r\n");
    texture = (void *)0xAAAAAAAAu;
    SetLastError(0);
    hr = D3DXCreateCubeTexture(device, 4, 1, 0, A8R8G8B8, POOL_MANAGED, &texture);
    line("error", GetLastError());
    line("=", (DWORD)hr);
    put("volume\r\n");
    SetLastError(0);
    hr = D3DXCreateVolumeTexture(device, width, height, depth, 1, 0, A8R8G8B8, POOL_MANAGED, &texture);
    line("error", GetLastError());
    line("=", (DWORD)hr);
}

static void failures(void) {
    void *texture = (void *)0xAAAAAAAAu;
    HANDLE held;
    of_a("missing a", device, "none");
    of_w("missing w", device, MISSING_W);
    of_a("empty", device, EMPTY);
    of_a("junk", device, JUNK);
    of_a("cut", device, CUT);
    of_a("directory", device, ".");
    of_a("nameless a", device, "");
    of_w("nameless w", device, EMPTY_W);
    of_a("null a", device, NULL);
    of_w("null w", device, NULL);
    of_a("null device", NULL, PICTURE);
    of_a("null device and path", NULL, NULL);
    of_a("null device missing", NULL, "none");
    extended = 1;
    of_a("ex device missing", device, "none");
    extended = 0;
    extended_("ex missing", device, "none", NULL, POOL_MANAGED);
    extended_("ex missing w", device, NULL, MISSING_W, POOL_MANAGED);
    extended_("ex null path", device, NULL, NULL, POOL_MANAGED);
    put("null out\r\n");
    SetLastError(0);
    last(D3DXCreateTextureFromFileA(device, PICTURE, NULL), texture);
    put("null out missing\r\n");
    SetLastError(0);
    last(D3DXCreateTextureFromFileA(device, "none", NULL), texture);
    refusal = (HRESULT)0x8876017C;
    of_a("refused", device, PICTURE);
    refusal = 0;
    held = CreateFileA(PICTURE, 0x40000000, 0, NULL, 3, 0x80, NULL);
    of_a("shared", device, PICTURE);
    CloseHandle(held);
}

void entry(void) {
    DWORD size;
    setup("d3dxtexpath");
    objects();
    size = bitmap(4, 4, 32);
    write(PICTURE, file, size);
    write(CUT, file, 60);
    write(JUNK, "junk junk junk", 14);
    write(EMPTY, "", 0);
    cases();
    failures();
    errors(file, size);
    DeleteFileA(PICTURE);
    DeleteFileA(CUT);
    DeleteFileA(JUNK);
    DeleteFileA(EMPTY);
    put("d3dxtexpath: end\r\n");
    ExitProcess(42);
}
