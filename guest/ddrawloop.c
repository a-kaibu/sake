/*
 * 性能の契約の DirectDraw のゲスト (ddrawloop): frames.txt に書いた数の画面を、オフスクリーン面の塗りつぶしと
 * Lock と、主面への転送で描く。1 画面あたりの確保の回数を、画面の数だけ違う二つの実行の差で測る (contracts/allocs.rs)。
 */
#include "out.h"
#include "ddraw.h"
#include "input.h"
#include "paint.h"

static const GUID IID_IDirectDraw7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

static SURFACE *offscreen(const char *name, DD *dd, DWORD width, DWORD height, DWORD bits) {
    DDSURFACEDESC2 d;
    SURFACE *surface = NULL;
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.width = width;
    d.height = height;
    d.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    d.format.size = sizeof d.format;
    if (bits == 8) {
        d.format.flags = DDPF_RGB | DDPF_PALETTEINDEXED8;
        d.format.bit_count = 8;
    } else {
        d.format.flags = DDPF_RGB;
        d.format.bit_count = 32;
        d.format.red_mask = 0x00FF0000u;
        d.format.green_mask = 0x0000FF00u;
        d.format.blue_mask = 0x000000FFu;
    }
    line(name, (DWORD)dd->vtbl->create_surface(dd, &d, &surface, NULL));
    return surface;
}

static HRESULT fill(SURFACE *surface, LONG left, LONG top, LONG right, LONG bottom, DWORD color) {
    DDBLTFX fx;
    DDRECT rect;
    zero(&fx, sizeof fx);
    fx.size = sizeof fx;
    fx.fill_color = color;
    rect.left = left;
    rect.top = top;
    rect.right = right;
    rect.bottom = bottom;
    return surface->vtbl->blt(surface, &rect, NULL, NULL, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

void entry(void) {
    WNDCLASSA wc;
    HINSTANCE instance;
    HWND window;
    DD *dd = NULL;
    SURFACE *primary = NULL;
    SURFACE *image = NULL;
    CLIPPER *clipper = NULL;
    DDSURFACEDESC2 d;
    DDRECT to;
    DWORD i, count;
    char text[16];
    DWORD read = 0;
    HANDLE file = CreateFileA("frames.txt", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (file == INVALID_HANDLE_VALUE || !ReadFile(file, text, sizeof(text), &read, NULL)) {
        ExitProcess(1);
    }
    CloseHandle(file);
    for (count = 0, i = 0; i < read && text[i] >= '0' && text[i] <= '9'; i++) {
        count = count * 10 + (DWORD)(text[i] - '0');
    }
    instance = GetModuleHandleA(NULL);
    {
        WNDCLASSA made = { 0, proc, 0, 0, instance, NULL, NULL, NULL, NULL, "SakeDdrawLoop" };
        wc = made;
    }
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeDdrawLoop", "ddraw", WS_POPUP, 0, 0, 320, 240, NULL, NULL, instance, NULL);
    DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL);
    dd->vtbl->set_cooperative_level(dd, window, DDSCL_NORMAL);
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS;
    d.caps.caps = DDSCAPS_PRIMARYSURFACE;
    dd->vtbl->create_surface(dd, &d, &primary, NULL);
    dd->vtbl->create_clipper(dd, 0, &clipper, NULL);
    clipper->vtbl->set_hwnd(clipper, 0, window);
    primary->vtbl->set_clipper(primary, clipper);
    image = offscreen("image", dd, 320, 240, 32);
    to.left = 0;
    to.top = 0;
    to.right = 320;
    to.bottom = 240;
    for (i = 0; i < count; i++) {
        DDSURFACEDESC2 locked;
        zero(&locked, sizeof locked);
        locked.size = sizeof locked;
        fill(image, 10, 10, 100, 100, 0x00ff0000u);
        if (image->vtbl->lock(image, NULL, &locked, DDLOCK_WAIT, NULL) == DD_OK) {
            ((DWORD *)locked.surface)[i] = i;
            image->vtbl->unlock(image, NULL);
        }
        primary->vtbl->blt(primary, &to, image, NULL, DDBLT_WAIT, NULL);
    }
    ExitProcess(42);
}
