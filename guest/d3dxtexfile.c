/*
 * D3DXCreateTextureFromFileInMemory{,Ex} (d3dx9_35.dll) が装置とテクスチャと面の何をどの順で呼び、何を書くか。
 *
 * 装置は d3dxtexfake.h の自作の物。CreateTexture は自作のテクスチャを返し、テクスチャと面の方法は呼ばれるたびに
 * 名前と引数を書く。答えの後に、作ったテクスチャごとに段の画素を書く。
 */
#include "d3dxtexobject.h"

IMPORT HRESULT WINAPI D3DXCreateTextureFromFileInMemory(void *device, const void *data, DWORD size, void **texture);
IMPORT HRESULT WINAPI D3DXCreateTextureFromFileInMemoryEx(void *device, const void *data, DWORD size, DWORD width, DWORD height, DWORD mips,
    DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);

static void plain(const char *name, const void *data, DWORD size) {
    void *texture = (void *)0xAAAAAAAAu;
    put(name);
    put("\r\n");
    ended(D3DXCreateTextureFromFileInMemory(device, data, size, &texture), texture);
}

struct ask {
    DWORD width, height, mips, usage, format, pool, filter, mip_filter, key;
};

static void extended_(const char *name, const void *data, DWORD size, struct ask a) {
    void *texture = (void *)0xAAAAAAAAu;
    DWORD info[7], i;
    HRESULT hr;
    for (i = 0; i < 7; i++) {
        info[i] = 0xBBBBBBBBu;
    }
    put(name);
    put("\r\n");
    hr = D3DXCreateTextureFromFileInMemoryEx(
        device, data, size, a.width, a.height, a.mips, a.usage, a.format, a.pool, a.filter, a.mip_filter, a.key, info, NULL, &texture);
    values("info", info, 7);
    ended(hr, texture);
}

static const struct ask BASE = {D, D, D, 0, 0, POOL_MANAGED, D, D, 0};

static void cases(void) {
    struct ask a;
    DWORD size;
    size = bitmap(4, 4, 32);
    plain("plain 4x4x32", file, size);
    size = bitmap(5, 3, 24);
    plain("plain 5x3x24", file, size);
    size = bitmap(8, 8, 32);
    extended_("ex base", file, size, BASE);
    a = BASE;
    a.mips = 1;
    a.pool = POOL_DEFAULT;
    extended_("ex default pool", file, size, a);
    a.pool = POOL_SYSTEMMEM;
    extended_("ex systemmem", file, size, a);
    a.pool = POOL_SCRATCH;
    extended_("ex scratch", file, size, a);
    a = BASE;
    a.mips = 1;
    a.width = 4;
    a.height = 4;
    extended_("ex shrink", file, size, a);
    a.filter = NONE;
    extended_("ex shrink none", file, size, a);
    a = BASE;
    a.mips = 0;
    a.mip_filter = POINT;
    extended_("ex mips point", file, size, a);
    a = BASE;
    a.mips = 2;
    a.format = R5G6B5;
    extended_("ex 565", file, size, a);
    a = BASE;
    a.mips = 1;
    a.key = 0xc8031001u;
    extended_("ex key", file, size, a);
    size = bitmap(5, 3, 32);
    a = BASE;
    a.mips = 1;
    extended_("ex 5x3", file, size, a);
    a.width = NONPOW2;
    a.height = NONPOW2;
    extended_("ex nonpow2", file, size, a);
    a.width = FROM_FILE;
    a.height = FROM_FILE;
    a.mips = FROM_FILE;
    a.format = FROM_FILE;
    extended_("ex from file", file, size, a);
    a = BASE;
    a.mips = 1;
    a.filter = 0;
    extended_("ex filter zero", file, size, a);
    a.filter = D;
    a.mips = 0;
    a.mip_filter = 0;
    extended_("ex mip filter zero", file, size, a);
}

/* アルファの桁の値で、画像の形式がどう変わるか。kind 0 は全部 0、1 は左上の一点だけ、2 は右下の一点だけが 1。 */
static void alphas(void) {
    DWORD kind, x, y, size;
    struct ask a = BASE;
    a.mips = 1;
    for (kind = 0; kind < 3; kind++) {
        size = bitmap(4, 4, 32);
        for (y = 0; y < 4; y++) {
            for (x = 0; x < 4; x++) {
                file[54 + (3 - y) * 16 + x * 4 + 3] = (BYTE)((kind == 1 && x == 0 && y == 0) || (kind == 2 && x == 3 && y == 3) ? 1 : 0);
            }
        }
        extended_(kind == 0 ? "alpha none" : kind == 1 ? "alpha first" : "alpha last", file, size, a);
    }
    size = bitmap(4, 4, 32);
    extended = 1;
    plain("plain ex device", file, size);
    extended_("ex ex device", file, size, a);
    extended = 0;
}

static void failures(void) {
    void *texture = (void *)0xAAAAAAAAu;
    DWORD size = bitmap(4, 4, 32);
    put("null data\r\n");
    ended(D3DXCreateTextureFromFileInMemory(device, NULL, size, &texture), texture);
    put("zero size\r\n");
    ended(D3DXCreateTextureFromFileInMemory(device, file, 0, &texture), texture);
    put("junk\r\n");
    ended(D3DXCreateTextureFromFileInMemory(device, "junk junk junk", 14, &texture), texture);
    put("short\r\n");
    ended(D3DXCreateTextureFromFileInMemory(device, file, 60, &texture), texture);
    put("null out\r\n");
    ended(D3DXCreateTextureFromFileInMemory(device, file, size, NULL), texture);
    put("null device\r\n");
    ended(D3DXCreateTextureFromFileInMemory(NULL, file, size, &texture), texture);
    refusal = (HRESULT)0x8876017C;
    plain("refused", file, size);
    refusal = 0;
}

void entry(void) {
    setup("d3dxtexfile");
    objects();
    cases();
    alphas();
    failures();
    put("d3dxtexfile: end\r\n");
    ExitProcess(42);
}
