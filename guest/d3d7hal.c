/*
 * Direct3D 7 の HAL の装置を作る描画先の場所。体験版 9ecfad46086a (吉里吉里2) は形式を名指さない DDSCAPS_3DDEVICE・
 * DDSCAPS_VIDEOMEMORY の面で HAL の装置を作り、続けてビデオメモリのテクスチャを作る。
 *
 * 描画先の性質と装置の GUID の組ごとに CreateSurface と CreateDevice の答え、書かれた番地が NULL か、描画先の性質と
 * 参照の数を書く。装置ができたら、GetCaps の値と、テクスチャの面の CreateSurface の答え・性質を書く。
 * 協調レベルは DDSCL_NORMAL で、画面には出さない。
 */
#include "out.h"
#include "ddraw.h"

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *driver, void **dd, const GUID *iid, void *outer);

static const GUID IID_DD7 = {0x15e65ec0u, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77u, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60u, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID GUID_HAL = {0x84e63de0u, 0x46aa, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}};
static const GUID GUID_TNL = {0xf5049e78u, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};

/* 仮想関数の表の番号で呼ぶ。 */
typedef HRESULT(WINAPI *CALL1)(void *self);
typedef HRESULT(WINAPI *CALL2)(void *self, void *a);
typedef HRESULT(WINAPI *CALL3)(void *self, const void *a, void *b);
typedef HRESULT(WINAPI *CREATE_DEVICE)(void *self, const GUID *guid, SURFACE *target, void **device);
#define SLOT(object, at) ((*(void ***)(object))[at])

static DDSURFACEDESC2 desc;
static DWORD caps[59];

static void prepare(DWORD wanted, DWORD width, DWORD height, int with_format) {
    DWORD i;
    for (i = 0; i < sizeof desc / 4; i++) {
        ((DWORD *)&desc)[i] = 0;
    }
    desc.size = sizeof desc;
    desc.flags = with_format ? 0x1007 : 7;
    desc.width = width;
    desc.height = height;
    desc.caps.caps = wanted;
    if (with_format) {
        desc.format.size = 32;
        desc.format.flags = 0x40;
        desc.format.bit_count = 32;
        desc.format.red_mask = 0xff0000;
        desc.format.green_mask = 0xff00;
        desc.format.blue_mask = 0xff;
    }
}

static SURFACE *surface(const char *name, DD *dd) {
    SURFACE *made = (SURFACE *)0x5a5a5a5a;
    line(name, (DWORD)dd->vtbl->create_surface(dd, &desc, &made, NULL));
    if (made == NULL || made == (SURFACE *)0x5a5a5a5a) {
        line("  out", (DWORD)made);
        return NULL;
    }
    prepare(0, 0, 0, 0);
    line("  desc", (DWORD)made->vtbl->get_surface_desc(made, &desc));
    line("  flags", desc.flags);
    line("  width", desc.width);
    line("  height", desc.height);
    line("  bits", desc.format.bit_count);
    line("  caps", desc.caps.caps);
    line("  caps2", desc.caps.caps2);
    return made;
}

static void show_caps(const char *name, void *device) {
    DWORD i;
    for (i = 0; i < sizeof caps / 4; i++) {
        caps[i] = 0;
    }
    line(name, (DWORD)((CALL2)SLOT(device, 3))(device, caps));
    for (i = 0; i < sizeof caps / 4; i++) {
        put("  caps.");
        put_hex(i);
        line("", caps[i]);
    }
}

static void device(const char *name, DD *dd, void *d3d, const GUID *guid, SURFACE *target, int with_caps) {
    void *made = (void *)0x5a5a5a5a;
    SURFACE *texture;
    line(name, (DWORD)((CREATE_DEVICE)SLOT(d3d, 4))(d3d, guid, target, &made));
    if (made == NULL || made == (void *)0x5a5a5a5a) {
        line("  out", (DWORD)made);
        return;
    }
    if (with_caps) {
        show_caps("  getcaps", made);
        prepare(0x10005000, 64, 64, 1);
        texture = surface("  texture", dd);
        if (texture != NULL) {
            line("  settexture", (DWORD)((HRESULT(WINAPI *)(void *, DWORD, void *))SLOT(made, 35))(made, 0, texture));
            line("  unset", (DWORD)((HRESULT(WINAPI *)(void *, DWORD, void *))SLOT(made, 35))(made, 0, NULL));
            line("  texture.release", texture->vtbl->release(texture));
        }
        prepare(0x10005000, 40, 24, 0);
        texture = surface("  texture.odd", dd);
        if (texture != NULL) {
            line("  texture.release", texture->vtbl->release(texture));
        }
    }
    line("  release", (DWORD)((CALL1)SLOT(made, 2))(made));
}

static void target(const char *name, DD *dd, void *d3d, DWORD wanted, int with_caps) {
    SURFACE *made;
    prepare(wanted, 64, 48, 0);
    made = surface(name, dd);
    if (made == NULL) {
        return;
    }
    device("  hal", dd, d3d, &GUID_HAL, made, with_caps);
    device("  tnl", dd, d3d, &GUID_TNL, made, 0);
    device("  rgb", dd, d3d, &GUID_RGB, made, 0);
    line("  target.release", made->vtbl->release(made));
}

void entry(void) {
    DD *dd = NULL;
    void *d3d = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7hal: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_DD7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    line("query", (DWORD)dd->vtbl->query_interface(dd, &IID_D3D7, &d3d));
    target("video", dd, d3d, 0x6000, 1);
    target("video.plain", dd, d3d, 0x6040, 0);
    target("local", dd, d3d, 0x10006000, 0);
    target("unplaced", dd, d3d, 0x2000, 0);
    target("unplaced.plain", dd, d3d, 0x2040, 0);
    target("nonlocal", dd, d3d, 0x20006000, 0);
    target("system", dd, d3d, 0x2840, 0);
    target("without3d", dd, d3d, 0x4040, 0);
    put("d3d7hal: exit\r\n");
    ExitProcess(42);
}
