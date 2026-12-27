/*
 * 前面の見える重なるウィンドウが持つ、WS_VISIBLE で作る縁のある大きさ 0 のポップアップと、その中のボタンを作るゲスト (user32)。
 *
 * Castle of the Winds の本体の作る順 (WS_POPUP・WS_VISIBLE・WS_BORDER・WS_CLIPCHILDREN の持ち主つきのポップアップを画面の下に作り、
 * 中に BUTTON を作る) をまねる。作る間に届くメッセージ (guest/winlog.h) と、様式、長方形、活性とフォーカスを書く。同じ実行ファイルを
 * Windows 実機と sake で動かし、標準出力と終了コードを比べる。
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
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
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

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    HWND popup;
    HWND button;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showpopup: start\r\n");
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
    name_next(1, "popup");
    popup = CreateWindowExA(0, "SakeShowPopup", "popup", 0x92800000u, 0, 1024, 0, 677, owner, NULL, module, NULL);
    call_end("popup", popup != NULL);
    logging = 0;
    state("popup", popup);
    logging = 1;
    drain();
    call_begin("button");
    button = CreateWindowExA(0, "BUTTON", "OK", 0x50000001u, 0, 0, 10, 10, popup, (HMENU)1, module, NULL);
    call_end("button", button != NULL);
    logging = 0;
    watch(2, button, "button");
    state("button", button);
    logging = 1;
    drain();
    logging = 0;
    put("showpopup: end\r\n");
    ExitProcess(42);
}
