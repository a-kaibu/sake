/*
 * 子を持つメニューつきの隠れたウィンドウを SW_SHOWNORMAL で見せるゲスト (7-Zip File Manager は、子へ SetFocus して隠れたまま
 * 活性になった主ウィンドウを、保存した置き場で見せる)。focused は子へ SetFocus してから、plain は SetFocus せずに見せる。
 *
 * 見せる呼び出しと UpdateWindow と、その後に取り出すメッセージで届くものを書く (guest/winlog.h)。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HMENU WINAPI CreateMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT id, LPCSTR text);

/* 前面を取れるかは前に動いたプロセスで変わるので、それで変わる WM_NCACTIVATE の引数とメニューの行を描くメッセージは書かず、
 * WM_WINDOWPOSCHANGED の旗は
 * 他のアプリのウィンドウとの重なりで変わる 0x40000000 と SWP_NOZORDER を落として書く。 */
static LRESULT CALLBACK shown_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    name_first(hwnd);
    if (msg == WM_NCACTIVATE || (msg >= 0x0091u && msg <= 0x0093u)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    if (msg == WM_WINDOWPOSCHANGED && logging) {
        WINDOWPOS kept = *(const WINDOWPOS *)lparam;
        LRESULT result;
        kept.flags &= ~0x40000004u;
        enter(hwnd, msg, wparam, (LPARAM)&kept);
        result = DefWindowProcA(hwnd, msg, wparam, lparam);
        leave(hwnd, msg, (LPARAM)&kept, result);
        return result;
    }
    return log_proc(hwnd, msg, wparam, lparam);
}

static void state(const char *name) {
    put(name);
    put_window(" focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put("\r\n");
}

static void scene(const char *name, int focus, HINSTANCE module) {
    HWND win, left, right, inner;
    HMENU menu = CreateMenu();
    AppendMenuA(menu, 0, 100, "File");
    put(name);
    put("\r\n");
    logging = 0;
    win = CreateWindowExA(0, "SakeShowChildren", "children", 0x00CF0000u, 30, 40, 300, 200, NULL, menu, module, NULL);
    watch(0, win, "win");
    left = CreateWindowExA(0, "SakeShowChild", "", 0x50000000u, 0, 0, 100, 80, win, (HMENU)1, module, NULL);
    watch(1, left, "left");
    inner = CreateWindowExA(0, "SakeShowChild", "", 0x50000000u, 10, 10, 40, 30, left, (HMENU)2, module, NULL);
    watch(2, inner, "inner");
    right = CreateWindowExA(0, "SakeShowChild", "", 0x50000000u, 120, 0, 100, 80, win, (HMENU)3, module, NULL);
    watch(3, right, "right");
    logging = 1;
    if (focus) {
        call_begin("focus");
        call_end("focus", SetFocus(right) != NULL);
    }
    state("before");
    watched_by_others = 1;
    on_screen = 1;
    call_begin("show");
    call_end("show", (DWORD)ShowWindow(win, 1));
    state("shown");
    call_begin("update");
    call_end("update", (DWORD)UpdateWindow(win));
    drain();
    logging = 0;
    DestroyWindow(win);
    watched_by_others = 0;
    on_screen = 0;
    logging = 1;
}

void entry(void) {
    WNDCLASSA wc = {0, shown_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeShowChildren"};
    HINSTANCE module = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.instance = module;
    wc.background = (HBRUSH)6;
    RegisterClassA(&wc);
    wc.class_name = "SakeShowChild";
    RegisterClassA(&wc);
    scene("focused", 1, module);
    scene("plain", 0, module);
    ExitProcess(42);
}
