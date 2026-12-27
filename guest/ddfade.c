/*
 * IDirectDrawGammaControl で画面の明るさの表を変えたときの答え。
 *
 * 通常の協調レベルと排他の全画面で、表を決めて読み直し、画面の DC の GetDeviceGammaRamp と主面の画素の GetPixel も読む。協調レベル・表示モード・面の作り直しの後に表が残るかも読む。
 */
#include "out.h"
#include "ddraw.h"
#include "input.h"
#include "paint.h"

#define SW_SHOWNORMAL 1

IMPORT HRESULT WINAPI DirectDrawCreate(GUID *driver, void **dd, void *outer);
static const GUID IID_IDirectDraw7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_IDirectDrawGammaControl = {0x69c11c3e, 0xb46b, 0x11d1, {0xad, 0x7a, 0x00, 0xc0, 0x4f, 0xc2, 0x9b, 0x4e}};

IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT BOOL WINAPI GetDeviceGammaRamp(HDC dc, void *ramp);

typedef struct GAMMA GAMMA;
typedef struct {
    UNKNOWN(GAMMA);
    METHOD(get_gamma_ramp, GAMMA *self, DWORD flags, WORD *ramp);
    METHOD(set_gamma_ramp, GAMMA *self, DWORD flags, WORD *ramp);
} GAMMA_VTBL;
struct GAMMA {
    GAMMA_VTBL *vtbl;
};

static HWND window;
static DD *dd;
static WORD made[768];
static WORD read_back[768];

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void settle(void) {
    MSG msg;
    int round;
    for (round = 0; round < 10; round++) {
        while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
            DispatchMessageA(&msg);
        }
        Sleep(20);
    }
}

static void word(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* 表の赤の 0・1・128・255 番目と、緑・青の 128 番目。`made` と同じかと、何も変えない表かも書く。 */
static void shape(void) {
    DWORD i;
    DWORD same = 1;
    DWORD identity = 1;
    for (i = 0; i < 768; i++) {
        if (read_back[i] != made[i]) {
            same = 0;
        }
        if (read_back[i] != (WORD)((i & 0xff) * 0x101)) {
            identity = 0;
        }
    }
    word("r0", read_back[0]);
    word("r1", read_back[1]);
    word("r128", read_back[128]);
    word("r255", read_back[255]);
    word("g128", read_back[384]);
    word("b128", read_back[640]);
    word("same", same);
    word("identity", identity);
}

static void poison(void) {
    DWORD i;
    for (i = 0; i < 768; i++) {
        read_back[i] = 0x5a5a;
    }
}

static void get(const char *name, GAMMA *gamma) {
    HDC screen;
    BOOL ok;
    poison();
    put(name);
    word("get", (DWORD)gamma->vtbl->get_gamma_ramp(gamma, 0, read_back));
    shape();
    put("\r\n");
    poison();
    screen = GetDC(NULL);
    ok = GetDeviceGammaRamp(screen, read_back);
    ReleaseDC(NULL, screen);
    put(name);
    word("device", (DWORD)ok);
    shape();
    put("\r\n");
}

/* 番号 i の語を (i & 0xff) * scale + base にする。緑は半分、青は逆順。 */
static void set(const char *name, GAMMA *gamma, DWORD scale, DWORD base) {
    DWORD i;
    for (i = 0; i < 256; i++) {
        made[i] = (WORD)(i * scale + base);
        made[256 + i] = (WORD)(i * scale / 2 + base);
        made[512 + i] = (WORD)((255 - i) * scale + base);
    }
    put(name);
    word("set", (DWORD)gamma->vtbl->set_gamma_ramp(gamma, 0, made));
    put("\r\n");
    settle();
    get(name, gamma);
}

static void identity_table(void) {
    DWORD i;
    for (i = 0; i < 768; i++) {
        made[i] = (WORD)((i & 0xff) * 0x101);
    }
}

static SURFACE *primary_surface(GAMMA **gamma) {
    DDSURFACEDESC2 d;
    SURFACE *primary = NULL;
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS;
    d.caps.caps = DDSCAPS_PRIMARYSURFACE;
    line("primary", (DWORD)dd->vtbl->create_surface(dd, &d, &primary, NULL));
    *gamma = NULL;
    line("gamma", (DWORD)primary->vtbl->query_interface(primary, &IID_IDirectDrawGammaControl, (void **)gamma));
    return primary;
}

static void drop(SURFACE *primary, GAMMA *gamma) {
    line("gamma.release", gamma->vtbl->release(gamma));
    line("primary.release", primary->vtbl->release(primary));
}

/* 画面に塗った色を、ウィンドウの DC で読む。 */
static void painted(const char *name, SURFACE *primary) {
    DDBLTFX fx;
    HDC mine;
    zero(&fx, sizeof fx);
    fx.size = sizeof fx;
    fx.fill_color = 0x00c08040u;
    put(name);
    word("fill", (DWORD)primary->vtbl->blt(primary, NULL, NULL, NULL, DDBLT_COLORFILL | DDBLT_WAIT, &fx));
    settle();
    mine = GetDC(window);
    word("pixel", GetPixel(mine, 100, 60));
    ReleaseDC(window, mine);
    put("\r\n");
}

/* ウィンドウを作る前に、`old` なら DirectDrawCreate から、ほかは DirectDrawCreateEx から作った DirectDraw で表を読む。 */
static void early(const char *name, BOOL old, const GUID *iid) {
    void *one = NULL;
    SURFACE *primary;
    GAMMA *gamma;
    put(name);
    put("\r\n");
    if (old) {
        line("early.create", (DWORD)DirectDrawCreate(NULL, &one, NULL));
    } else {
        line("early.create", (DWORD)DirectDrawCreateEx(NULL, &one, &IID_IDirectDraw7, NULL));
    }
    dd = NULL;
    line("early.ask", (DWORD)((DD *)one)->vtbl->query_interface((DD *)one, iid, (void **)&dd));
    ((DD *)one)->vtbl->release((DD *)one);
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, DDSCL_NORMAL));
    primary = primary_surface(&gamma);
    identity_table();
    get(name, gamma);
    drop(primary, gamma);
    line("dd.release", dd->vtbl->release(dd));
}

void entry(void) {
    WNDCLASSA wc;
    SURFACE *primary;
    GAMMA *gamma;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddfade: start\r\n");
    early("early.ex", FALSE, &IID_IDirectDraw7);
    early("early.old", TRUE, &IID_IDirectDraw7);
    zero(&wc, sizeof wc);
    wc.proc = proc;
    wc.class_name = "ddfade";
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "ddfade", "ddfade", 0x80000000u, 0, 0, 640, 480, NULL, NULL, wc.instance, NULL);
    ShowWindow(window, SW_SHOWNORMAL);
    settle();
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL));

    put("bare\r\n");
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, DDSCL_NORMAL));
    primary = primary_surface(&gamma);
    identity_table();
    get("bare.first", gamma);
    set("bare.half", gamma, 0x80, 0);
    identity_table();
    line("bare.back", (DWORD)gamma->vtbl->set_gamma_ramp(gamma, 0, made));
    drop(primary, gamma);

    put("normal\r\n");
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, window, DDSCL_NORMAL));
    primary = primary_surface(&gamma);
    identity_table();
    get("normal.first", gamma);
    set("normal.half", gamma, 0x80, 0);
    identity_table();
    line("normal.back", (DWORD)gamma->vtbl->set_gamma_ramp(gamma, 0, made));
    drop(primary, gamma);

    put("exclusive\r\n");
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, window, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN));
    line("mode", (DWORD)dd->vtbl->set_display_mode(dd, 640, 480, 32, 0, 0));
    settle();
    primary = primary_surface(&gamma);
    identity_table();
    get("full.first", gamma);
    painted("full.before", primary);
    set("full.half", gamma, 0x80, 0);
    painted("full.halved", primary);
    set("full.black", gamma, 0, 0);
    set("full.raised", gamma, 0x40, 0x4000);
    set("full.steep", gamma, 0x200, 0);
    set("full.half.again", gamma, 0x80, 0);
    line("mode.800", (DWORD)dd->vtbl->set_display_mode(dd, 800, 600, 32, 0, 0));
    settle();
    line("restored", (DWORD)primary->vtbl->restore(primary));
    get("full.moded", gamma);
    set("full.half.third", gamma, 0x80, 0);
    drop(primary, gamma);
    primary = primary_surface(&gamma);
    get("full.remade", gamma);
    set("full.half.fourth", gamma, 0x80, 0);
    line("level.normal", (DWORD)dd->vtbl->set_cooperative_level(dd, window, DDSCL_NORMAL));
    settle();
    get("left", gamma);
    line("restore.mode", (DWORD)dd->vtbl->restore_display_mode(dd));
    settle();
    get("left.restored", gamma);
    drop(primary, gamma);

    put("again\r\n");
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, window, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN));
    line("mode", (DWORD)dd->vtbl->set_display_mode(dd, 640, 480, 32, 0, 0));
    settle();
    primary = primary_surface(&gamma);
    identity_table();
    get("again.first", gamma);
    set("again.half", gamma, 0x80, 0);
    drop(primary, gamma);
    line("dd.release", dd->vtbl->release(dd));
    settle();
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, window, DDSCL_NORMAL));
    primary = primary_surface(&gamma);
    identity_table();
    get("reborn", gamma);
    drop(primary, gamma);
    line("dd.release", dd->vtbl->release(dd));
    put("ddfade: exit\r\n");
    ExitProcess(42);
}
