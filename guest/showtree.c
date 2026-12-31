/*
 * 見える子と孫のある隠れた重なるウィンドウを ShowWindow で見せる。届くメッセージ (guest/winlog.h) と、後から取り出す
 * 描画を書く。comctl32 の ReBar を帯を作ってから見せる場面と同じ形。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT void *WINAPI GetStockObject(int object);

static HINSTANCE module;

/* WM_NCACTIVATE の引数は、起こしたプロセスがその時に前面かで変わる (見せ方の動きではない) ので書かない。 */
static LRESULT CALLBACK tree_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    name_first(hwnd);
    if (msg == WM_NCACTIVATE) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    return log_proc(hwnd, msg, wparam, lparam);
}

static HWND make(const char *name, int slot, HWND parent, DWORD style, int x, int y, int width, int height) {
    HWND window;
    name_next(slot, name);
    window = CreateWindowExA(0, "SakeTree", name, style, x, y, width, height, parent, NULL, module, NULL);
    put_value(name, window != NULL);
    put("\r\n");
    return window;
}

static void step(const char *name, DWORD result) {
    call_end(name, result);
    drain();
}

void entry(void) {
    WNDCLASSA wc;
    HWND top, bar, one, two;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showtree: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = tree_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = GetStockObject(0);
    wc.menu_name = NULL;
    wc.class_name = "SakeTree";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    on_screen = 1;
    watched_by_others = 1;
    top = make("top", 0, NULL, 0x00CF0000u, 60, 60, 400, 260);
    bar = make("bar", 1, top, 0x50000000u, 0, 0, 300, 60);
    one = make("one", 2, bar, 0x50000000u, 10, 10, 80, 30);
    two = make("two", 3, bar, 0x50000000u, 100, 10, 80, 30);
    drain();
    logging = 1;
    call_begin("show");
    step("show", (DWORD)ShowWindow(top, 5));
    logging = 0;
    (void)one;
    (void)two;
    put("showtree: end\r\n");
    ExitProcess(42);
}
