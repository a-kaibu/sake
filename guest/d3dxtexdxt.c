/*
 * D3DXCreateTextureFromFileInMemoryEx (d3dx9_35.dll) が DXT の DDS から作るテクスチャの形式と段と塊と画素。
 *
 * 装置は d3dxtexfake.h、テクスチャと面は d3dxtexobject.h の自作の物。同じ形式の写し、画素ごとの形式への展開、
 * フィルタ、上の段を飛ばす旗を変える。どの場合もファイルにある段だけを頼む。
 */
#include "d3dxtexobject.h"
#include "d3dxdxts.h"

IMPORT HRESULT WINAPI D3DXCreateTextureFromFileInMemoryEx(void *device, const void *data, DWORD size, DWORD width, DWORD height, DWORD mips,
    DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);

static void of_side(const char *name, const void *data, DWORD size, DWORD side, DWORD levels, DWORD format, DWORD filter, DWORD mip_filter) {
    void *texture = (void *)0xAAAAAAAAu;
    DWORD info[7], i;
    HRESULT hr;
    for (i = 0; i < 7; i++) {
        info[i] = 0xBBBBBBBBu;
    }
    put(name);
    put("\r\n");
    hr = D3DXCreateTextureFromFileInMemoryEx(device, data, size, side, side, levels, 0, format, POOL_MANAGED, filter, mip_filter, 0, info, NULL, &texture);
    values("info", info, 7);
    ended(hr, texture);
}

static void of(const char *name, const void *data, DWORD size, DWORD levels, DWORD format, DWORD filter, DWORD mip_filter) {
    of_side(name, data, size, D, levels, format, filter, mip_filter);
}

/* 辺が 4 の倍数でない段 (6・3・1) を持つ 12x12 と、ディザの無いフィルタ。 */
#define TWELVE(n)                                                                                                \
    of_side("twelve" #n, DDS_TWELVE##n, sizeof DDS_TWELVE##n, NONPOW2, D, 0, D, D);                              \
    of_side("twelve none" #n, DDS_TWELVE##n, sizeof DDS_TWELVE##n, NONPOW2, D, 0, NONE, NONE);                   \
    of("same none" #n, DDS_CHAIN##n, sizeof DDS_CHAIN##n, D, 0, NONE, NONE)

#define SAME(n)                                              \
    of("same" #n, DDS_CHAIN##n, sizeof DDS_CHAIN##n, D, 0, D, D); \
    of("same wide" #n, DDS_WIDE##n, sizeof DDS_WIDE##n, 1, 0, D, D)
#define DECODE(n)                                                                    \
    of("none" #n, DDS_WIDE##n, sizeof DDS_WIDE##n, 1, A8R8G8B8, NONE, D);            \
    of("dither" #n, DDS_WIDE##n, sizeof DDS_WIDE##n, 1, A8R8G8B8, D, D);             \
    of("565none" #n, DDS_WIDE##n, sizeof DDS_WIDE##n, 1, R5G6B5, NONE, D);           \
    of("565" #n, DDS_WIDE##n, sizeof DDS_WIDE##n, 1, R5G6B5, D, D);                  \
    of("chain" #n, DDS_CHAIN##n, sizeof DDS_CHAIN##n, D, A8R8G8B8, D, D)

/* 画素ごとの 4x4 の画像を DXT5 にした、アルファの塊。 */
#define ALPHA(name)                                                          \
    of("alpha " #name, DDS_##name, sizeof DDS_##name, 1, DXT5, NONE, D);     \
    of("alpha dither " #name, DDS_##name, sizeof DDS_##name, 1, DXT5, D, D)

static void all(void) {
    ALPHA(TWO);
    ALPHA(THREE);
    ALPHA(RAMP);
    ALPHA(ODD);
    ALPHA(HALF);
    ALPHA(FAR);
    ALPHA(WIDE);
    ALPHA(NINE);
    SAME(1);
    SAME(2);
    SAME(3);
    SAME(4);
    SAME(5);
    DECODE(1);
    DECODE(2);
    DECODE(3);
    DECODE(4);
    DECODE(5);
    TWELVE(1);
    TWELVE(3);
    TWELVE(5);
    of("levels2", DDS_CHAIN1, sizeof DDS_CHAIN1, 2, 0, D, D);
    of("skip", DDS_CHAIN3, sizeof DDS_CHAIN3, D, 0, D, 1u << 26 | BOX);
    of("x8", DDS_WIDE5, sizeof DDS_WIDE5, 1, X8R8G8B8, NONE, D);
    of("4444", DDS_WIDE3, sizeof DDS_WIDE3, 1, A4R4G4B4, D, D);
}

void entry(void) {
    setup("d3dxtexdxt");
    objects();
    all();
    put("d3dxtexdxt: end\r\n");
    ExitProcess(42);
}
