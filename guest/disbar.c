/*
 * 無効にした、メニューのあるウィンドウの DrawMenuBar を呼ぶゲスト (user32、モーダルの箱を出している間の本体。Castle of the Winds)。
 *
 * 呼び出しの間に届くメッセージ (guest/winlog.h) と長方形とスタイルを書く。同じ実行ファイルを Windows 実機と sake で動かし、
 * 標準出力と終了コードを比べる。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HMENU WINAPI CreateMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR text);

static void state(const char *when, HWND hwnd) {
    RECT window;
    RECT client;
    GetWindowRect(hwnd, &window);
    GetClientRect(hwnd, &client);
    put(when);
    put_screen_rect(" window", &window);
    put_rect(" client", &client);
    put_value(" style", (DWORD)GetWindowLongA(hwnd, GWL_STYLE));
    put("\r\n");
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HMENU bar;
    HWND window;
    BOOL drawn;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("disbar: start\r\n");
    wc.proc = naming_proc;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeDisBar";
    RegisterClassA(&wc);
    bar = CreateMenu();
    AppendMenuA(bar, 0, 100u, "&File");
    name_next(0, "parent");
    window = CreateWindowExA(0, "SakeDisBar", "SakeDisBar", 0x00CF0000u, 40, 40, 320, 240, NULL, bar, module, NULL);
    ShowWindow(window, 1);
    drain();
    SetFocus(NULL);
    drain();
    EnableWindow(window, FALSE);
    drain();
    on_screen = 1;
    logging = 1;
    call_begin("disabled");
    drawn = DrawMenuBar(window);
    call_end("disabled", (DWORD)drawn);
    drain();
    logging = 0;
    state("disabled", window);
    put("disbar: end\r\n");
    ExitProcess(42);
}
