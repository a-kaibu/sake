/*
 * DirectDrawCreateClipper で作る、どの DirectDraw の子でもないクリッパの縦断シナリオ (体験版 2199 が主面に使う形)。
 * 引数の判定、参照の数、DirectDraw を手放した後の寿命と、枠のあるウィンドウへの主面の転送 (クライアントの中だけを写し、
 * 画面の外へ出る転送先も受ける) を書く。
 *
 * 出力には、実行のたびに変わる値 (アドレス) と、画面の大きさから決まる値を含めない。
 */
#include "out.h"
#include "ddraw.h"
#include "gdi.h"
#include "paint.h"

IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT HRESULT WINAPI DirectDrawCreateClipper(DWORD flags, CLIPPER **clipper, void *outer);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);

static const GUID IID_IDirectDraw7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

#define WS_FRAMED 0x00CA0000u
#define SW_SHOWDEFAULT 10

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 64x48 の面: 左上の 4 分の 1 ごとに違う色。 */
static SURFACE *image(DD *dd) {
    static const DWORD colors[4] = {0x00102030u, 0x00405060u, 0x00708090u, 0x00a0b0c0u};
    DDSURFACEDESC2 d;
    SURFACE *surface = NULL;
    DWORD i;
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.width = 64;
    d.height = 48;
    d.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    d.format.size = sizeof d.format;
    d.format.flags = DDPF_RGB;
    d.format.bit_count = 32;
    d.format.red_mask = 0x00FF0000u;
    d.format.green_mask = 0x0000FF00u;
    d.format.blue_mask = 0x000000FFu;
    line("image", (DWORD)dd->vtbl->create_surface(dd, &d, &surface, NULL));
    for (i = 0; i < 4; i++) {
        DDBLTFX fx;
        DDRECT rect;
        zero(&fx, sizeof fx);
        fx.size = sizeof fx;
        fx.fill_color = colors[i];
        rect.left = (LONG)(i % 2 * 32);
        rect.top = (LONG)(i / 2 * 24);
        rect.right = rect.left + 32;
        rect.bottom = rect.top + 24;
        line("image.fill", (DWORD)surface->vtbl->blt(surface, &rect, NULL, NULL, DDBLT_COLORFILL | DDBLT_WAIT, &fx));
    }
    return surface;
}

static DWORD pixel(HWND window, int x, int y) {
    HDC dc = GetDC(window);
    DWORD color = GetPixel(dc, x, y);
    ReleaseDC(window, dc);
    return color;
}

/* ウィンドウが開く・閉じる動きの間、画面の画素は動いている画と混ざる (CI の Windows)。0.3 秒の間変わらなくなってから書く。 */
static void at(const char *name, HWND window, int x, int y) {
    DWORD before;
    DWORD color = pixel(window, x, y);
    do {
        before = color;
        Sleep(300);
        color = pixel(window, x, y);
    } while (color != before);
    line(name, color);
}

static HWND framed(int x, int y) {
    HWND window = CreateWindowExA(0, "SakeClipFree", "SakeClipFree", WS_FRAMED, x, y, 200, 150, NULL, NULL, GetModuleHandleA(NULL), NULL);
    line("window", window != NULL);
    line("show", (DWORD)ShowWindow(window, SW_SHOWDEFAULT));
    /* 開く動き (と、前のウィンドウの閉じる動き) の間に主面へ写すと、混ざった画素のまま残る (CI の Windows)。終わるまで待つ。 */
    Sleep(1000);
    return window;
}

static void blt(const char *name, SURFACE *primary, SURFACE *source, LONG left, LONG top, LONG right, LONG bottom) {
    DDRECT to;
    to.left = left;
    to.top = top;
    to.right = right;
    to.bottom = bottom;
    line(name, (DWORD)primary->vtbl->blt(primary, &to, source, NULL, DDBLT_WAIT, NULL));
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    HWND got = NULL;
    DD *dd = NULL;
    SURFACE *primary = NULL;
    SURFACE *source;
    CLIPPER *clipper = NULL;
    CLIPPER *second = NULL;
    CLIPPER *found = NULL;
    DDSURFACEDESC2 d;
    DWORD size;
    POINT origin;
    RECT client;
    int width;
    int height;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddclipfree: start\r\n");
    width = GetSystemMetrics(0);
    height = GetSystemMetrics(1);

    /* 引数の判定と、DirectDraw の無いときのスロット。 */
    line("create", (DWORD)DirectDrawCreateClipper(0, &clipper, NULL));
    line("create.out", clipper != NULL);
    second = (CLIPPER *)0x1234;
    line("flags", (DWORD)DirectDrawCreateClipper(1, &second, NULL));
    line("flags.out", (DWORD)second);
    second = (CLIPPER *)0x1234;
    line("outer", (DWORD)DirectDrawCreateClipper(0, &second, clipper));
    line("outer.out", (DWORD)second);
    second = (CLIPPER *)0x1234;
    line("both", (DWORD)DirectDrawCreateClipper(1, &second, clipper));
    line("both.out", (DWORD)second);
    line("null", (DWORD)DirectDrawCreateClipper(0, NULL, NULL));
    line("initialize", (DWORD)clipper->vtbl->initialize(clipper, NULL, 0));
    line("get_hwnd.none", (DWORD)clipper->vtbl->get_hwnd(clipper, &got));
    size = 0;
    line("list.none", (DWORD)clipper->vtbl->get_clip_list(clipper, NULL, NULL, &size));
    line("add_ref", clipper->vtbl->add_ref(clipper));
    line("release", clipper->vtbl->release(clipper));

    line("dd", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL));
    line("dd.add_ref", dd->vtbl->add_ref(dd));
    line("dd.release", dd->vtbl->release(dd));

    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = "SakeClipFree";
    line("class", RegisterClassA(&wc) != 0);
    window = framed(100, 90);
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, window, DDSCL_NORMAL));
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS;
    d.caps.caps = DDSCAPS_PRIMARYSURFACE;
    line("primary", (DWORD)dd->vtbl->create_surface(dd, &d, &primary, NULL));
    line("set_hwnd", (DWORD)clipper->vtbl->set_hwnd(clipper, 0, window));
    line("get_hwnd", (DWORD)clipper->vtbl->get_hwnd(clipper, &got));
    line("get_hwnd.same", got == window);
    line("set_clipper", (DWORD)primary->vtbl->set_clipper(primary, clipper));
    line("clipper.release", clipper->vtbl->release(clipper));
    line("get_clipper", (DWORD)primary->vtbl->get_clipper(primary, &found));
    line("get_clipper.same", found == clipper);
    line("found.release", found->vtbl->release(found));
    source = image(dd);

    /* クライアントの一部へ、同じ大きさで写す。 */
    origin.x = 0;
    origin.y = 0;
    ClientToScreen(window, &origin);
    GetClientRect(window, &client);
    line("client.width", (DWORD)client.right);
    line("client.height", (DWORD)client.bottom);
    blt("inside", primary, source, origin.x + 10, origin.y + 20, origin.x + 74, origin.y + 68);
    at("inside.before", window, 9, 20);
    at("inside.first", window, 10, 20);
    at("inside.right", window, 42, 20);
    at("inside.below", window, 10, 44);
    at("inside.last", window, 73, 67);
    at("inside.after", window, 74, 67);

    /* ウィンドウの枠の上から始まる転送先: クライアントの中だけが変わる。 */
    blt("frame", primary, source, origin.x - 32, origin.y - 24, origin.x + 32, origin.y + 24);
    at("frame.first", window, 0, 0);
    at("frame.last", window, 31, 23);
    at("frame.after", window, 32, 23);

    /* 画面いっぱいより大きい転送先 (拡大)。画素の境目がクライアントに入らない大きさにして、一色になることを書く。 */
    blt("beyond", primary, source, -width * 4, -height * 4, width, height);
    at("beyond.first", window, 0, 0);
    at("beyond.last", window, client.right - 1, client.bottom - 1);
    blt("beyond.right", primary, source, 0, 0, width * 8, height * 8);
    at("beyond.right.first", window, 0, 0);
    at("beyond.right.last", window, client.right - 1, client.bottom - 1);

    /* クライアントの全体。 */
    blt("whole", primary, source, origin.x, origin.y, origin.x + client.right, origin.y + client.bottom);
    at("whole.first", window, 0, 0);
    at("whole.right", window, client.right - 1, 0);
    at("whole.below", window, 0, client.bottom - 1);
    at("whole.last", window, client.right - 1, client.bottom - 1);

    /* 画面のまったく外、空、裏返しの矩形。 */
    blt("outside", primary, source, -200, -200, -136, -152);
    blt("empty", primary, source, 100, 100, 100, 148);
    blt("reversed", primary, source, 164, 100, 100, 148);
    at("kept", window, 0, 0);
    line("destroy", (DWORD)DestroyWindow(window));

    /* 左上が画面の外へ出たウィンドウ: 画面の中に見えるクライアントは変わる。 */
    window = framed(-60, -50);
    line("off.set_hwnd", (DWORD)clipper->vtbl->set_hwnd(clipper, 0, window));
    origin.x = 0;
    origin.y = 0;
    ClientToScreen(window, &origin);
    blt("off", primary, source, origin.x, origin.y, origin.x + client.right, origin.y + client.bottom);
    at("off.middle", window, client.right / 2 - 1, client.bottom / 2 - 1);
    at("off.right", window, client.right - 1, client.bottom / 2 - 1);
    at("off.below", window, client.right / 2 - 1, client.bottom - 1);
    at("off.last", window, client.right - 1, client.bottom - 1);
    line("off.destroy", (DWORD)DestroyWindow(window));

    line("source.release", source->vtbl->release(source));
    line("primary.release", primary->vtbl->release(primary));

    /* DirectDraw を手放しても、子でないクリッパは残る。 */
    line("late", (DWORD)DirectDrawCreateClipper(0, &second, NULL));
    line("late.dd.release", dd->vtbl->release(dd));
    line("late.add_ref", second->vtbl->add_ref(second));
    line("late.release", second->vtbl->release(second));
    line("late.last", second->vtbl->release(second));
    put("ddclipfree: done\r\n");
    ExitProcess(42);
}
