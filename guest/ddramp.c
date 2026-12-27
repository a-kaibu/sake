/*
 * IDirectDrawGammaControl で表を決めた後の読み直しと、面や DirectDraw を作り直した後の表。
 *
 * 画面の色が目に見えて変わらないように、決める表は初めの表の各語を 1 段 (0x101) より小さくずらしたものだけにし、終わりに初めの表へ戻す。値は書かず、どの表と同じかだけを書く。
 */
#include "out.h"
#include "ddraw.h"
#include "input.h"
#include "paint.h"

static const GUID IID_IDirectDraw7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_IDirectDrawGammaControl = {0x69c11c3e, 0xb46b, 0x11d1, {0xad, 0x7a, 0x00, 0xc0, 0x4f, 0xc2, 0x9b, 0x4e}};

IMPORT BOOL WINAPI GetDeviceGammaRamp(HDC dc, void *ramp);
IMPORT BOOL WINAPI SetDeviceGammaRamp(HDC dc, void *ramp);

typedef struct GAMMA GAMMA;
typedef struct {
    UNKNOWN(GAMMA);
    METHOD(get_gamma_ramp, GAMMA *self, DWORD flags, WORD *ramp);
    METHOD(set_gamma_ramp, GAMMA *self, DWORD flags, WORD *ramp);
} GAMMA_VTBL;
struct GAMMA {
    GAMMA_VTBL *vtbl;
};

static DD *dd;
static WORD first[768];
static WORD low[768];
static WORD high[768];
static WORD read_back[768];

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

static DWORD same(const WORD *table) {
    DWORD i;
    for (i = 0; i < 768; i++) {
        if (read_back[i] != table[i]) {
            return 0;
        }
    }
    return 1;
}

static void word(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* 読んだ表が、初めの表・下へずらした表・上へずらした表のどれと同じか。 */
static void which(const char *name, DWORD got) {
    word(name, got);
    word("first", same(first));
    word("low", same(low));
    word("high", same(high));
}

static void poison(void) {
    DWORD i;
    for (i = 0; i < 768; i++) {
        read_back[i] = 0x5a5a;
    }
}

static void device(const char *name) {
    HDC screen = GetDC(NULL);
    poison();
    put(name);
    which("device", (DWORD)GetDeviceGammaRamp(screen, read_back));
    put("\r\n");
    ReleaseDC(NULL, screen);
}

static void get(const char *name, GAMMA *gamma) {
    poison();
    put(name);
    which("get", (DWORD)gamma->vtbl->get_gamma_ramp(gamma, 0, read_back));
    put("\r\n");
    device(name);
}

static void set(const char *name, GAMMA *gamma, WORD *table) {
    put(name);
    word("set", (DWORD)gamma->vtbl->set_gamma_ramp(gamma, 0, table));
    put("\r\n");
    get(name, gamma);
}

static SURFACE *open(GAMMA **gamma) {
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

static void start(void) {
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, DDSCL_NORMAL));
}

/*
 * 隠れたウィンドウを排他の全画面にして (表示モードは替えない)、決めた表が画面の DC に届くかと、協調レベルを戻した後と放した後の表を読む。
 */
static void exclusive(void) {
    SURFACE *primary;
    GAMMA *gamma;
    WNDCLASSA class;
    HWND window;
    zero(&class, sizeof class);
    class.proc = DefWindowProcA;
    class.instance = GetModuleHandleA(NULL);
    class.class_name = "ddramp";
    RegisterClassA(&class);
    window = CreateWindowExA(0, "ddramp", "ddramp", 0x80000000u, 0, 0, 64, 64, NULL, NULL, class.instance, NULL);
    put("exclusive\r\n");
    start();
    line("level.full", (DWORD)dd->vtbl->set_cooperative_level(dd, window, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN));
    primary = open(&gamma);
    get("full.made", gamma);
    set("full.low", gamma, low);
    line("level.left", (DWORD)dd->vtbl->set_cooperative_level(dd, window, DDSCL_NORMAL));
    get("full.left", gamma);
    drop(primary, gamma);
    device("full.dropped");
    line("level.back", (DWORD)dd->vtbl->set_cooperative_level(dd, window, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN));
    primary = open(&gamma);
    get("full.remade", gamma);
    set("full.high", gamma, high);
    drop(primary, gamma);
    line("dd.release", dd->vtbl->release(dd));
    device("full.closed");
}

void entry(void) {
    SURFACE *primary;
    GAMMA *gamma;
    HDC screen;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddramp: start\r\n");
    screen = GetDC(NULL);
    if (!GetDeviceGammaRamp(screen, first)) {
        line("no.ramp", 0);
        ExitProcess(1);
    }
    for (i = 0; i < 768; i++) {
        DWORD value = first[i];
        DWORD step = (i & 0xff) % 7 * 0x1d + 1;
        low[i] = (WORD)(value > step ? value - step : value);
        high[i] = (WORD)(value + step < 0x10000 ? value + step : value);
    }
    start();
    primary = open(&gamma);
    get("made", gamma);
    set("low", gamma, low);
    set("high", gamma, high);
    drop(primary, gamma);
    device("dropped");
    primary = open(&gamma);
    get("remade", gamma);
    set("low.again", gamma, low);
    drop(primary, gamma);
    line("dd.release", dd->vtbl->release(dd));
    device("closed");
    start();
    primary = open(&gamma);
    get("reopened", gamma);
    set("back", gamma, first);
    drop(primary, gamma);
    line("dd.release", dd->vtbl->release(dd));
    exclusive();
    line("restore", (DWORD)SetDeviceGammaRamp(screen, first));
    device("end");
    ReleaseDC(NULL, screen);
    put("ddramp: exit\r\n");
    ExitProcess(42);
}
