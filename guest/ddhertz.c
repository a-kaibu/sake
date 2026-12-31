/*
 * DirectDraw の SetDisplayMode にリフレッシュレートを渡したときの規則を測る。
 *
 * レートの値は画面ごとに違うので書き出さない。EnumDisplayModes (DDEDM_REFRESHRATES) が 640×480・32 ビットに並べるレートを使い、
 * 値そのものでなく「並んだレートと同じか」だけを書く。表示を変えるので CI の Windows だけで動かす。
 */
#include "out.h"
#include "ddraw.h"

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_DD2 = {0xb3a6f3e0, 0x2b43, 0x11cf, {0xa2, 0xde, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *, void **, const GUID *, void *);

#define RATES 32

static DWORD listed[RATES];
static DWORD count;
static DDSURFACEDESC2 mode;

static HRESULT WINAPI seen(DDSURFACEDESC2 *desc, void *context) {
    (void)context;
    if (desc->width == 640 && desc->height == 480 && desc->format.bit_count == 32 && count < RATES) {
        listed[count++] = desc->refresh_rate;
    }
    return 1;
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 今のモードのレートと画面の周波数が `rate` と同じか。 */
static void now(DD *dd, const char *name, DWORD rate) {
    DWORD i, frequency = 0;
    for (i = 0; i < sizeof mode; i++) ((BYTE *)&mode)[i] = 0;
    mode.size = sizeof mode;
    put(name);
    put("=");
    put_hex((DWORD)dd->vtbl->get_display_mode(dd, &mode));
    put(",");
    put_hex(mode.width);
    put(",");
    put_hex(mode.format.bit_count);
    put(",");
    put_hex(mode.refresh_rate == rate);
    put(",");
    put_hex((DWORD)dd->vtbl->get_monitor_frequency(dd, &frequency));
    put(",");
    put_hex(frequency == rate);
    put("\r\n");
}

static void set(DD *dd, const char *name, DWORD width, DWORD height, DWORD bits, DWORD rate, DWORD flags) {
    line(name, (DWORD)dd->vtbl->set_display_mode(dd, width, height, bits, rate, flags));
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    DD *dd7, *dd2;
    DWORD i, listed_ok, first;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeDdhertz";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDdhertz", "ddhertz", WS_POPUP, 100, 100, 160, 120, NULL, NULL, GetModuleHandleA(NULL), NULL);
    line("window", window != NULL);
    dd7 = NULL;
    line("createex", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd7, &IID_DD7, NULL));
    line("enum", (DWORD)dd7->vtbl->enum_display_modes(dd7, 1, NULL, NULL, seen));
    line("listed", count != 0);
    first = listed[0];

    /* 通常の協調レベル */
    line("coop", (DWORD)dd7->vtbl->set_cooperative_level(dd7, window, 8));
    set(dd7, "normal.listed", 640, 480, 32, first, 0);
    set(dd7, "normal.one", 640, 480, 32, 1, 0);
    line("normal.restore", (DWORD)dd7->vtbl->restore_display_mode(dd7));

    line("coop-exc", (DWORD)dd7->vtbl->set_cooperative_level(dd7, window, 0x11));
    set(dd7, "exc.listed", 640, 480, 32, first, 0);
    now(dd7, "exc.listed.now", first);
    set(dd7, "exc.zero", 640, 480, 32, 0, 0);
    now(dd7, "exc.zero.now", first);
    /* 並ばないレートは断り、モードを変えない。 */
    set(dd7, "exc.one", 800, 600, 32, 1, 0);
    now(dd7, "exc.one.now", first);
    set(dd7, "exc.61", 800, 600, 32, 61, 0);
    set(dd7, "exc.huge", 800, 600, 32, 100000, 0);
    set(dd7, "exc.all", 800, 600, 32, 0xffffffff, 0);
    now(dd7, "exc.all.now", first);
    /* 並ぶレートはどれも決まる。 */
    listed_ok = 1;
    for (i = 0; i < count; i++) {
        listed_ok &= dd7->vtbl->set_display_mode(dd7, 640, 480, 32, listed[i], 0) == 0;
    }
    line("exc.every-listed", listed_ok);
    set(dd7, "bits16.listed", 640, 480, 16, first, 0);
    now(dd7, "bits16.listed.now", first);
    set(dd7, "bits16.one", 640, 480, 16, 1, 0);
    /* 引数の確かめの順 */
    set(dd7, "order.size-listed", 641, 481, 32, first, 0);
    set(dd7, "order.size-one", 641, 481, 32, 1, 0);
    set(dd7, "order.bits-one", 640, 480, 12, 1, 0);
    set(dd7, "order.flags-one", 640, 480, 32, 1, 0x8000);
    set(dd7, "order.flags-listed", 640, 480, 32, first, 0x8000);
    set(dd7, "order.standard", 640, 480, 32, first, 1);
    set(dd7, "order.standard-one", 640, 480, 32, 1, 1);
    line("restore", (DWORD)dd7->vtbl->restore_display_mode(dd7));

    dd2 = NULL;
    line("query2", (DWORD)dd7->vtbl->query_interface(dd7, &IID_DD2, (void **)&dd2));
    line("coop2", (DWORD)dd2->vtbl->set_cooperative_level(dd2, window, 0x11));
    set(dd2, "v2.listed", 800, 600, 32, first, 0);
    now(dd2, "v2.listed.now", first);
    set(dd2, "v2.one", 640, 480, 32, 1, 0);
    line("restore2", (DWORD)dd2->vtbl->restore_display_mode(dd2));

    ExitProcess(42);
}
