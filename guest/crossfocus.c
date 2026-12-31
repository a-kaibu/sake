/*
 * 一つの重なる窓の中のボタンから、別の重なる窓へフォーカスが移るときに、ボタンと親の手続きが見る最後のエラーを問うゲスト
 * (持ち主のあるプロパティシートを閉じるときの移り)。ボタンの手続きも書き換えて書き、各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI SetActiveWindow(HWND hwnd);
IMPORT LONG WINAPI SetWindowLongA(HWND hwnd, int index, LONG value);
IMPORT LRESULT WINAPI CallWindowProcA(void *proc, HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);

IMPORT HWND WINAPI SetParent(HWND child, HWND parent);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);

static void *original;

/* 活性とフォーカスと色の問いだけを、入ったときの最後のエラーと書く。 */
static void seen(HWND hwnd, UINT message) {
    DWORD now = GetLastError();
    if (logging && (message == 0x6u || message == 0x7u || message == 0x8u || message == 0x1cu || message == 0x86u || message == 0x135u || message == 0x281u)) {
        indent();
        put_window("proc", hwnd);
        put_value(" msg", message);
        put_value(" error", now);
        put("\r\n");
    }
    SetLastError(now);
}

static LRESULT CALLBACK top(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    seen(hwnd, message);
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

static LRESULT CALLBACK pushed(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    seen(hwnd, message);
    return CallWindowProcA(original, hwnd, message, wparam, lparam);
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc = {0, top, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeCross"};
    HWND first, second, button, owned, page, inner;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crossfocus: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.instance = module;
    RegisterClassA(&wc);
    first = CreateWindowExA(0, "SakeCross", "first", 0x00CF0000u, 100, 100, 240, 160, NULL, NULL, module, NULL);
    second = CreateWindowExA(0, "SakeCross", "second", 0x80C00000u, 400, 100, 240, 160, NULL, NULL, module, NULL);
    button = CreateWindowExA(0, "BUTTON", "ok", 0x50010001u, 20, 20, 80, 24, first, NULL, module, NULL);
    watch(0, first, "first");
    watch(1, second, "second");
    watch(2, button, "button");
    ShowWindow(first, 5);
    ShowWindow(second, 5);
    original = (void *)SetWindowLongA(button, -4, (LONG)pushed);

    logging = 0;
    SetActiveWindow(first);
    SetFocus(button);
    logging = 1;
    call_begin("setactive");
    call_end("setactive", SetActiveWindow(second) == first);

    logging = 0;
    SetActiveWindow(first);
    SetFocus(first);
    logging = 1;
    call_begin("fromtop");
    call_end("fromtop", SetActiveWindow(second) == first);

    logging = 0;
    SetActiveWindow(first);
    owned = CreateWindowExA(0, "SakeCross", "owned", 0x90C00000u, 150, 300, 240, 160, first, NULL, module, NULL);
    inner = CreateWindowExA(0, "BUTTON", "ok", 0x50010001u, 20, 20, 80, 24, owned, NULL, module, NULL);
    watch(3, owned, "owned");
    watch(4, inner, "inner");
    SetWindowLongA(inner, -4, (LONG)pushed);
    SetActiveWindow(owned);
    SetFocus(inner);
    logging = 1;
    call_begin("toowner");
    call_end("toowner", SetActiveWindow(first) == owned);

    logging = 0;
    page = CreateWindowExA(0, "SakeCross", "page", 0x50000000u, 0, 60, 200, 60, owned, NULL, module, NULL);
    watch(5, page, "page");
    SetParent(inner, page);
    SetActiveWindow(owned);
    SetFocus(inner);
    logging = 1;
    call_begin("nested");
    call_end("nested", SetActiveWindow(first) == owned);

    logging = 0;
    SetActiveWindow(owned);
    SetFocus(inner);
    EnableWindow(first, FALSE);
    EnableWindow(first, TRUE);
    logging = 1;
    call_begin("reenabled");
    call_end("reenabled", SetActiveWindow(first) == owned);

    logging = 0;
    put("crossfocus: end\r\n");
    ExitProcess(42);
}
