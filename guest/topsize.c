/*
 * 見える一番外の重なるウィンドウを MoveWindow と SetWindowPos で動かし、大きさを替える。子の無いもの、子と孫のあるもの、
 * WS_CLIPCHILDREN で子のあるものを順に問う。届くメッセージ (guest/winlog.h) と、後から取り出す描画を書く。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int width, int height, BOOL repaint);
IMPORT void *WINAPI GetStockObject(int object);

#define SWP_NOMOVE 0x0002u
#define SWP_NOSIZE 0x0001u
#define SWP_NOZORDER 0x0004u
#define SWP_NOACTIVATE 0x0010u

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

static void family(const char *name, DWORD style, int depth) {
    HWND top, child;
    put(name);
    put("\r\n");
    top = make("top", 0, NULL, style, 60, 60, 400, 260);
    ShowWindow(top, 5);
    if (depth > 0) {
        child = make("child", 1, top, 0x50000000u, 0, 0, 200, 60);
        if (depth > 1) {
            make("grand", 2, child, 0x50000000u, 10, 10, 80, 30);
        }
    }
    drain();
    logging = 1;
    call_begin("move");
    step("move", (DWORD)MoveWindow(top, 90, 70, 400, 260, 1));
    call_begin("move.grow");
    step("move.grow", (DWORD)MoveWindow(top, 90, 70, 440, 280, 1));
    call_begin("move.shrink");
    step("move.shrink", (DWORD)MoveWindow(top, 90, 70, 380, 240, 1));
    call_begin("move.both");
    step("move.both", (DWORD)MoveWindow(top, 70, 50, 420, 270, 1));
    call_begin("pos.grow");
    step("pos.grow", (DWORD)SetWindowPos(top, NULL, 0, 0, 460, 290, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE));
    call_begin("pos.shrink");
    step("pos.shrink", (DWORD)SetWindowPos(top, NULL, 0, 0, 360, 220, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE));
    call_begin("pos.move");
    step("pos.move", (DWORD)SetWindowPos(top, NULL, 100, 80, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE));
    logging = 0;
    DestroyWindow(top);
    drain();
}

void entry(void) {
    WNDCLASSA wc;
        out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("topsize: start\r\n");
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
    family("alone", 0x00CF0000u, 0);
    family("tree", 0x00CF0000u, 2);
    family("clip", 0x02CF0000u, 2);
    put("topsize: end\r\n");
    ExitProcess(42);
}
