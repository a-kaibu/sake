/*
 * 旗の使わない DDBLTFX を渡した転送 (ddraw の IDirectDrawSurface7::Blt) の縦断シナリオ。体験版 b502b06fe9f1 (QLIE) は、画面へ写す Blt に
 * 0 で埋めて大きさだけ入れた DDBLTFX を DDBLT_WAIT だけで渡す。
 *
 * DDBLTFX を渡さない転送、0 で埋めたもの、大きさの違うもの、旗の無い欄に値のあるものの、答えと写った画素を書く。
 */
#include "out.h"
#include "ddraw.h"

#define DDSCAPS_OFFSCREENPLAIN 0x40u
#define DDSCAPS_SYSTEMMEMORY 0x800u
#define DDBLT_WAITF 0x01000000u
#define DDBLT_COLORFILLF 0x00000400u

typedef void *HMODULE;
IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE mod, const char *name);

static const GUID IID_IDirectDraw7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

static SURFACE *offscreen(DD *dd, DWORD width, DWORD height) {
    DDSURFACEDESC2 d;
    SURFACE *surface = NULL;
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    d.width = width;
    d.height = height;
    zero(&d.format, sizeof d.format);
    d.format.size = sizeof d.format;
    d.format.flags = DDPF_RGB;
    d.format.bit_count = 32;
    d.format.red_mask = 0x00FF0000u;
    d.format.green_mask = 0x0000FF00u;
    d.format.blue_mask = 0x000000FFu;
    if (dd->vtbl->create_surface(dd, &d, &surface, NULL) != DD_OK) {
        return NULL;
    }
    return surface;
}

static void fill(SURFACE *surface, DWORD color) {
    DDBLTFX fx;
    zero(&fx, sizeof fx);
    fx.size = sizeof fx;
    fx.fill_color = color;
    surface->vtbl->blt(surface, NULL, NULL, NULL, DDBLT_WAITF | DDBLT_COLORFILLF, &fx);
}

static DWORD pixel(SURFACE *surface) {
    DDSURFACEDESC2 d;
    DWORD value;
    zero(&d, sizeof d);
    d.size = sizeof d;
    if (surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT, NULL) != DD_OK) {
        return 0xdeadbeef;
    }
    value = ((DWORD *)d.surface)[0] & 0xFFFFFFu;
    surface->vtbl->unlock(surface, NULL);
    return value;
}

static void one(const char *name, SURFACE *to, SURFACE *from, DDBLTFX *fx) {
    DDRECT rect = {0, 0, 8, 8};
    fill(to, 0x111111);
    line(name, (DWORD)to->vtbl->blt(to, &rect, from, &rect, DDBLT_WAITF, fx));
    line("  pixel", pixel(to));
}

void entry(void) {
    typedef HRESULT(WINAPI * CREATE)(GUID *, void **, const GUID *, void *);
    DD *dd = NULL;
    SURFACE *to;
    SURFACE *from;
    DDBLTFX fx;
    CREATE create;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddbltfx: start\r\n");
    create = (CREATE)GetProcAddress(LoadLibraryA("ddraw.dll"), "DirectDrawCreateEx");
    line("create", (DWORD)create(NULL, (void **)&dd, &IID_IDirectDraw7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    to = offscreen(dd, 8, 8);
    from = offscreen(dd, 8, 8);
    fill(from, 0x654321);
    one("none", to, from, NULL);
    zero(&fx, sizeof fx);
    fx.size = sizeof fx;
    one("zeroed", to, from, &fx);
    fx.fill_color = 0x00FF00;
    one("color", to, from, &fx);
    zero(&fx, sizeof fx);
    one("size.none", to, from, &fx);
    fx.size = sizeof fx - 4;
    one("size.short", to, from, &fx);
    put("ddbltfx: exit\r\n");
    ExitProcess(42);
}
