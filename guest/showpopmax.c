/*
 * 持ち主つきの見える幅 0 のポップアップを SW_SHOWMAXIMIZED で見せるゲスト (user32)。
 *
 * Castle of the Winds の本体の順 (画面の下に置いた WS_POPUP・WS_VISIBLE・WS_BORDER・WS_CLIPCHILDREN のポップアップを作り、
 * ShowWindow(popup, SW_SHOWMAXIMIZED) を呼ぶ) をまねる。届くメッセージと、様式、長方形、活性とフォーカスを書く。
 */
#include "winlog.h"

/* キーボードの INPUT (i686 の 28 バイト)。 */
typedef struct {
    DWORD type;
    unsigned short vk;
    unsigned short scan;
    DWORD flags;
    DWORD time;
    DWORD extra;
    DWORD union_rest[2];
} KEY_INPUT;

IMPORT UINT WINAPI SendInput(UINT count, const void *inputs, int size);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI IsZoomed(HWND hwnd);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);

/* このプロセスが最後の入力を受けたことにする (Shift の押しと離し。Windows 実機はそうしないと SetForegroundWindow を拒む)。 */
static void take_last_input(void) {
    static KEY_INPUT inputs[2];
    inputs[0].type = 1;
    inputs[0].vk = 0x10;
    inputs[1].type = 1;
    inputs[1].vk = 0x10;
    inputs[1].flags = 2;
    SendInput(2, inputs, sizeof(KEY_INPUT));
}

static void state(const char *when, HWND hwnd) {
    RECT window;
    RECT client;
    GetWindowRect(hwnd, &window);
    GetClientRect(hwnd, &client);
    put(when);
    put_screen_rect(" window", &window);
    put_rect(" client", &client);
    put_value(" style", (DWORD)GetWindowLongA(hwnd, GWL_STYLE));
    put_value(" ex_style", (DWORD)GetWindowLongA(hwnd, GWL_EXSTYLE));
    put_value(" visible", (DWORD)IsWindowVisible(hwnd));
    put_window(" focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put("\r\n");
}

static HWND button;

static LRESULT CALLBACK holding_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    name_first(hwnd);
    if (msg == WM_CREATE && is_watched(hwnd)) {
        button = CreateWindowExA(0, "BUTTON", "OK", 0x50000001u, 0, 0, 60, 24, hwnd, (HMENU)1, GetModuleHandleA(NULL), NULL);
    }
    /* ボタンが塗る前の問い合わせは DC とウィンドウのハンドルを持ち、実行ごとに変わるので書かない。 */
    if (msg == 0x0135u) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    return log_proc(hwnd, msg, wparam, lparam);
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    HWND popup;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showpopmax: start\r\n");
    wc.proc = naming_proc;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeShowPopup";
    RegisterClassA(&wc);
    take_last_input();
    name_next(0, "owner");
    owner = CreateWindowExA(0, "SakeShowPopup", "owner", 0x00CF0000u, 40, 40, 320, 240, NULL, NULL, module, NULL);
    ShowWindow(owner, 5);
    SetForegroundWindow(owner);
    drain();
    on_screen = 1;
    logging = 1;
    call_begin("popup");
    wc.proc = holding_proc;
    wc.class_name = "SakeShowPopMax";
    RegisterClassA(&wc);
    name_next(1, "popup");
    popup = CreateWindowExA(0, "SakeShowPopMax", "popup", 0x92800000u, 0, 1024, 0, 677, owner, NULL, module, NULL);
    call_end("popup", popup != NULL);
    logging = 0;
    watch(2, button, "button");
    state("popup", popup);
    state("button", button);
    logging = 1;
    drain();
    call_begin("maximize");
    call_end("maximize", ShowWindow(popup, 3) != 0);
    drain();
    logging = 0;
    state("popup", popup);
    state("button", button);
    state("owner", owner);
    put_value("zoomed", (DWORD)IsZoomed(popup));
    put("\r\n");
    put("showpopmax: end\r\n");
    ExitProcess(42);
}
