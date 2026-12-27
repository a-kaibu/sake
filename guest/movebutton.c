/*
 * 見えるポップアップの中の見える押しボタンを、大きさを変えずに MoveWindow で動かすゲスト (user32)。
 *
 * Castle of the Winds の本体の順 (WS_CLIPCHILDREN のポップアップを見せた後、親の外にあるボタンと中にあるボタンを描き直しを
 * 求めて動かす) をまねる。親に届くメッセージと、ボタンの長方形、動かした後の親のクライアントの画素を書く。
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
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);
IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT DWORD WINAPI GetPixel(HANDLE dc, int x, int y);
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
static HWND second;

static LRESULT CALLBACK holding_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    name_first(hwnd);
    if (msg == WM_CREATE && is_watched(hwnd)) {
        button = CreateWindowExA(0, "BUTTON", "OK", 0x50000001u, 2000, 8, 60, 24, hwnd, (HMENU)1, GetModuleHandleA(NULL), NULL);
        second = CreateWindowExA(0, "BUTTON", "NO", 0x50000000u, 8, 8, 60, 24, hwnd, (HMENU)2, GetModuleHandleA(NULL), NULL);
    }
    /* ボタンが塗る前の問い合わせは DC とウィンドウのハンドルを持ち、実行ごとに変わるので書かない。 */
    if (msg == 0x0135u) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    return log_proc(hwnd, msg, wparam, lparam);
}

/* 親のクライアントの行 `y` の、左端の列 `x` から 8 画素おきの 12 画素。 */
static void pixels(HWND hwnd, int x, int y) {
    HANDLE dc = GetDC(hwnd);
    int i;
    put_value("row", (DWORD)y);
    for (i = 0; i < 12; i++) {
        put_value(" ", GetPixel(dc, x + i * 8, y));
    }
    put("\r\n");
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    HWND popup;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("movebutton: start\r\n");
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
    wc.class_name = "SakeMoveButton";
    RegisterClassA(&wc);
    name_next(1, "popup");
    popup = CreateWindowExA(0, "SakeMoveButton", "popup", 0x92800000u, 0, 1024, 0, 677, owner, NULL, module, NULL);
    call_end("popup", popup != NULL);
    logging = 0;
    watch(2, button, "button");
    state("popup", popup);
    state("button", button);
    logging = 1;
    drain();
    watch(3, second, "second");
    logging = 1;
    ShowWindow(popup, 3);
    drain();
    /* 親の外から中へ。 */
    call_begin("enter");
    call_end("enter", MoveWindow(button, 100, 50, 60, 24, TRUE));
    drain();
    /* 中から中へ。 */
    call_begin("within");
    call_end("within", MoveWindow(second, 30, 120, 60, 24, TRUE));
    drain();
    /* フォーカスのあるボタンを親の外へ出して、戻す。 */
    SetFocus(button);
    drain();
    call_begin("leave");
    call_end("leave", MoveWindow(button, 2000, 50, 60, 24, TRUE));
    drain();
    call_begin("back");
    call_end("back", MoveWindow(button, 100, 50, 60, 24, TRUE));
    drain();
    logging = 0;
    state("button", button);
    state("second", second);
    pixels(popup, 8, 20);
    pixels(popup, 50, 62);
    pixels(popup, 120, 132);
    put("movebutton: end\r\n");
    ExitProcess(42);
}
