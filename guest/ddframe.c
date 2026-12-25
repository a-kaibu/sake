/*
 * 枠のあるウィンドウのクリッパを付けた主面への転送 (ddraw の IDirectDrawSurface7::Blt) の縦断シナリオ。体験版 b502b06fe9f1 (QLIE) は、
 * 題名の欄のあるフォームのクライアントへ、ClientToScreen の場所の主面への Blt で絵を写す。
 *
 * 転送先をクライアントちょうど・枠と題名の欄へはみ出す矩形・右下へはみ出す矩形・二倍に広げた矩形・題名の欄の中だけにして、クライアントの
 * 五か所の色を GetDC の GetPixel で書く。色は転送元の列と行 (GetPixel では 0xYY00XX) なので、どの場所が写ったかが分かる。
 */
#include "out.h"
#include "ddraw.h"
#include "input.h"
#include "paint.h"

#define WIDTH 64
#define HEIGHT 48
#define STYLE 0x02CA0000u
#define SW_SHOWDEFAULT 10

static const GUID IID_IDirectDraw7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);

static HWND window;
static SURFACE *primary;
static SURFACE *image;

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void pattern(void) {
    DDSURFACEDESC2 d;
    DWORD x;
    DWORD y;
    zero(&d, sizeof d);
    d.size = sizeof d;
    line("lock", (DWORD)image->vtbl->lock(image, NULL, &d, DDLOCK_WAIT, NULL));
    for (y = 0; y < HEIGHT; y++) {
        DWORD *row = (DWORD *)((BYTE *)d.surface + (LONG)y * d.pitch);
        for (x = 0; x < WIDTH; x++) {
            row[x] = x << 16 | y;
        }
    }
    line("unlock", (DWORD)image->vtbl->unlock(image, NULL));
}

/* 転送先は、クライアントの左上からの矩形。 */
static void shown(const char *name, const POINT *origin, int left, int top, int right, int bottom) {
    static const int SPOTS[5][2] = {{0, 0}, {63, 0}, {0, 47}, {63, 47}, {20, 30}};
    RECT whole = {0, 0, WIDTH, HEIGHT};
    DDRECT to;
    HBRUSH brush = CreateSolidBrush(0x00808080u);
    HDC dc = GetDC(window);
    int i;
    FillRect(dc, &whole, brush);
    to.left = origin->x + left;
    to.top = origin->y + top;
    to.right = origin->x + right;
    to.bottom = origin->y + bottom;
    line(name, (DWORD)primary->vtbl->blt(primary, &to, image, NULL, DDBLT_WAIT, NULL));
    for (i = 0; i < 5; i++) {
        put(" ");
        put_hex(GetPixel(dc, SPOTS[i][0], SPOTS[i][1]));
    }
    put("\r\n");
    ReleaseDC(window, dc);
    DeleteObject(brush);
}

void entry(void) {
    WNDCLASSA wc;
    DD *dd = NULL;
    CLIPPER *clipper = NULL;
    DDSURFACEDESC2 d;
    RECT outer;
    RECT rect = {0, 0, WIDTH, HEIGHT};
    POINT origin = {0, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddframe: start\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeFrame";
    line("class", RegisterClassA(&wc) != 0);
    AdjustWindowRectEx(&rect, STYLE, 0, 0);
    window = CreateWindowExA(0, "SakeFrame", "frame", STYLE, 200, 150, 256, rect.bottom - rect.top, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, window, DDSCL_NORMAL));
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS;
    d.caps.caps = DDSCAPS_PRIMARYSURFACE;
    line("primary", (DWORD)dd->vtbl->create_surface(dd, &d, &primary, NULL));
    line("clipper", (DWORD)dd->vtbl->create_clipper(dd, 0, &clipper, NULL));
    line("clipper.set_hwnd", (DWORD)clipper->vtbl->set_hwnd(clipper, 0, window));
    line("primary.set_clipper", (DWORD)primary->vtbl->set_clipper(primary, clipper));
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    d.width = WIDTH;
    d.height = HEIGHT;
    d.format.size = sizeof d.format;
    d.format.flags = DDPF_RGB;
    d.format.bit_count = 32;
    d.format.red_mask = 0x00FF0000u;
    d.format.green_mask = 0x0000FF00u;
    d.format.blue_mask = 0x000000FFu;
    line("image", (DWORD)dd->vtbl->create_surface(dd, &d, &image, NULL));
    pattern();
    line("show", (DWORD)ShowWindow(window, SW_SHOWDEFAULT));
    ClientToScreen(window, &origin);
    GetWindowRect(window, &outer);
    line("framed", origin.x > outer.left && origin.y > outer.top);
    shown("client", &origin, 0, 0, WIDTH, HEIGHT);
    shown("over.left", &origin, -8, -16, WIDTH - 8, HEIGHT - 16);
    shown("over.bottom", &origin, 20, 30, WIDTH + 20, HEIGHT + 30);
    shown("twice", &origin, -WIDTH / 2, -HEIGHT / 2, WIDTH * 3 / 2, HEIGHT * 3 / 2);
    shown("outside", &origin, 0, -HEIGHT, WIDTH, 0);
    line("image.release", image->vtbl->release(image));
    line("primary.release", primary->vtbl->release(primary));
    line("clipper.release", clipper->vtbl->release(clipper));
    line("dd.release", dd->vtbl->release(dd));
    line("destroy", (DWORD)DestroyWindow(window));
    put("ddframe: exit\r\n");
    ExitProcess(42);
}
