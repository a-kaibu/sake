/*
 * Direct3D 7 の HAL の装置の DXT テクスチャの描画。4×4 画素の塊を 1 つ持つ DXT1〜DXT5 のテクスチャを、画素の中心がテクセルの中心に当たる
 * 四角で 32 ビットの描画先へ点の標本化で写し、16 画素の値を書く。
 *
 * 描画先とテクスチャは Lock して読み書きする。システムメモリとの間の DXT の転送はしない。
 */
#include "out.h"
#include "ddraw.h"

int _fltused = 0;

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *driver, void **dd, const GUID *iid, void *outer);

static const GUID IID_DD7 = {0x15e65ec0u, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77u, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_HAL = {0x84e63de0u, 0x46aa, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}};

#define SLOT(object, at) ((*(void ***)(object))[at])
typedef HRESULT(WINAPI *CREATE_DEVICE)(void *self, const GUID *guid, SURFACE *target, void **device);
typedef HRESULT(WINAPI *PLAIN)(void *self);
typedef HRESULT(WINAPI *TWO)(void *self, DWORD a, DWORD b);
typedef HRESULT(WINAPI *THREE)(void *self, DWORD a, DWORD b, DWORD c);
typedef HRESULT(WINAPI *SET_TEXTURE)(void *self, DWORD stage, void *texture);
typedef HRESULT(WINAPI *DRAW)(void *self, DWORD kind, DWORD fvf, void *vertices, DWORD count, DWORD flags);

typedef struct {
    float x;
    float y;
    float z;
    float rhw;
    float u;
    float v;
} VERTEX;

/* 塊の 4 語まで。DXT1 は色の 2 語、ほかは α の 2 語と色の 2 語。 */
typedef struct {
    const char *name;
    DWORD four_cc;
    DWORD words[4];
} BLOCK;

#define DXT(n) (0x00545844u | ((DWORD)('0' + (n)) << 24))

static const BLOCK BLOCKS[] = {
    /* 赤と青の 4 色。行ごとに番号 0・1・2・3。 */
    {"dxt1.four", DXT(1), {0x001ff800u, 0xe4e4e4e4u, 0, 0}},
    /* c0 < c1 の 3 色と透明。 */
    {"dxt1.three", DXT(1), {0xabcd1234u, 0xe4e4e4e4u, 0, 0}},
    /* 中間の色の丸め。 */
    {"dxt1.round", DXT(1), {0x0821ffdfu, 0xe4e4e4e4u, 0, 0}},
    {"dxt1.near", DXT(1), {0x39e73a08u, 0xe4e4e4e4u, 0, 0}},
    {"dxt2", DXT(2), {0x76543210u, 0xfedcba98u, 0xf81f8410u, 0xe4e4e4e4u}},
    {"dxt3", DXT(3), {0x76543210u, 0xfedcba98u, 0x8410f81fu, 0xe4e4e4e4u}},
    /* a0 = 200 > a1 = 30 の 8 段。番号は 0 から 7 の繰り返し。 */
    {"dxt4", DXT(4), {0xc6881ec8u, 0xfac688fau, 0x001ff800u, 0xe4e4e4e4u}},
    /* a0 = 30 < a1 = 200 の 6 段と 0・255。 */
    {"dxt5", DXT(5), {0xc688c81eu, 0xfac688fau, 0x07e0001fu, 0xe4e4e4e4u}},
};

static DDSURFACEDESC2 desc;

static void zero(void) {
    DWORD i;
    for (i = 0; i < sizeof desc / 4; i++) {
        ((DWORD *)&desc)[i] = 0;
    }
    desc.size = sizeof desc;
}

static SURFACE *target_of(DD *dd) {
    SURFACE *made = NULL;
    zero();
    desc.flags = 0x1007;
    desc.width = 16;
    desc.height = 16;
    desc.caps.caps = 0x6040;
    desc.format.size = 32;
    desc.format.flags = 0x40;
    desc.format.bit_count = 32;
    desc.format.red_mask = 0xff0000;
    desc.format.green_mask = 0xff00;
    desc.format.blue_mask = 0xff;
    dd->vtbl->create_surface(dd, &desc, &made, NULL);
    return made;
}

static SURFACE *texture_of(DD *dd, DWORD four_cc) {
    SURFACE *made = NULL;
    zero();
    desc.flags = 0x1007;
    desc.width = 4;
    desc.height = 4;
    desc.caps.caps = 0x5000;
    desc.format.size = 32;
    desc.format.flags = 4;
    desc.format.four_cc = four_cc;
    dd->vtbl->create_surface(dd, &desc, &made, NULL);
    return made;
}

static void draw(void *device, DWORD blend) {
    static VERTEX quad[4];
    DWORD i;
    for (i = 0; i < 4; i++) {
        quad[i].x = (i & 1u) != 0 ? 3.5f : -0.5f;
        quad[i].y = (i & 2u) != 0 ? 3.5f : -0.5f;
        quad[i].z = 0.5f;
        quad[i].rhw = 1.0f;
        quad[i].u = (i & 1u) != 0 ? 1.0f : 0.0f;
        quad[i].v = (i & 2u) != 0 ? 1.0f : 0.0f;
    }
    ((TWO)SLOT(device, 20))(device, 27, blend); /* ALPHABLENDENABLE */
    ((TWO)SLOT(device, 20))(device, 19, 5);     /* SRCBLEND = SRCALPHA */
    ((TWO)SLOT(device, 20))(device, 20, 6);     /* DESTBLEND = INVSRCALPHA */
    ((PLAIN)SLOT(device, 5))(device);
    line("  draw", (DWORD)((DRAW)SLOT(device, 25))(device, 5, 0x104, quad, 4, 0));
    ((PLAIN)SLOT(device, 6))(device);
}

static void show(void *device, SURFACE *target, const char *name, DWORD blend) {
    DWORD x, y;
    ((HRESULT(WINAPI *)(void *, DWORD, void *, DWORD, DWORD, float, DWORD))SLOT(device, 10))(device, 0, NULL, 1, 0x00405060u, 1.0f, 0);
    draw(device, blend);
    zero();
    if (target->vtbl->lock(target, NULL, &desc, 0x11, NULL) != 0) {
        return;
    }
    put("  ");
    put(name);
    for (y = 0; y < 4; y++) {
        for (x = 0; x < 4; x++) {
            put(" ");
            put_hex(((const DWORD *)((const BYTE *)desc.surface + y * (DWORD)desc.pitch))[x]);
        }
    }
    put("\r\n");
    target->vtbl->unlock(target, NULL);
}

static HRESULT WINAPI listed(DDPIXELFORMAT *format, void *context) {
    (void)context;
    put("  listed flags=");
    put_hex(format->flags);
    put(" four=");
    put_hex(format->four_cc);
    put(" bits=");
    put_hex(format->bit_count);
    put(" masks=");
    put_hex(format->red_mask);
    put(" ");
    put_hex(format->green_mask);
    put(" ");
    put_hex(format->blue_mask);
    put(" ");
    put_hex(format->alpha_mask);
    put("\r\n");
    return 1;
}

void entry(void) {
    DD *dd = NULL;
    void *d3d = NULL;
    void *device = NULL;
    SURFACE *target;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddzdxt: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_DD7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    line("query", (DWORD)dd->vtbl->query_interface(dd, &IID_D3D7, &d3d));
    target = target_of(dd);
    if (target == NULL) {
        ExitProcess(44);
    }
    line("device", (DWORD)((CREATE_DEVICE)SLOT(d3d, 4))(d3d, &GUID_HAL, target, &device));
    if (device == NULL) {
        ExitProcess(45);
    }
    line("formats", (DWORD)((HRESULT(WINAPI *)(void *, void *, void *))SLOT(device, 4))(device, (void *)listed, NULL));
    ((TWO)SLOT(device, 20))(device, 22, 1); /* CULLMODE = NONE */
    ((THREE)SLOT(device, 37))(device, 0, 1, 2);  /* COLOROP = SELECTARG1 */
    ((THREE)SLOT(device, 37))(device, 0, 2, 2);  /* COLORARG1 = TEXTURE */
    ((THREE)SLOT(device, 37))(device, 0, 4, 2);  /* ALPHAOP = SELECTARG1 */
    ((THREE)SLOT(device, 37))(device, 0, 5, 2);  /* ALPHAARG1 = TEXTURE */
    ((THREE)SLOT(device, 37))(device, 0, 16, 1); /* MAGFILTER = POINT */
    ((THREE)SLOT(device, 37))(device, 0, 17, 1); /* MINFILTER = POINT */
    for (i = 0; i < sizeof BLOCKS / sizeof BLOCKS[0]; i++) {
        const BLOCK *block = &BLOCKS[i];
        SURFACE *texture = texture_of(dd, block->four_cc);
        DWORD count = block->four_cc == DXT(1) ? 2 : 4;
        DWORD word;
        put(block->name);
        put("\r\n");
        if (texture == NULL) {
            line("  missing", 0);
            continue;
        }
        zero();
        if (texture->vtbl->lock(texture, NULL, &desc, 0x21, NULL) != 0) {
            line("  lock", 1);
            continue;
        }
        for (word = 0; word < count; word++) {
            ((DWORD *)desc.surface)[word] = block->words[word];
        }
        texture->vtbl->unlock(texture, NULL);
        line("  set", (DWORD)((SET_TEXTURE)SLOT(device, 35))(device, 0, texture));
        show(device, target, "plain", 0);
        show(device, target, "blended", 1);
        ((SET_TEXTURE)SLOT(device, 35))(device, 0, NULL);
        texture->vtbl->release(texture);
    }
    put("ddzdxt: exit\r\n");
    ExitProcess(42);
}
