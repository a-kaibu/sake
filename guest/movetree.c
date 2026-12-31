/*
 * 見える子と孫のある隠れた重なるウィンドウを見せ、見えたまま子と親の大きさと位置を替える。届くメッセージ
 * (guest/winlog.h) と、後から取り出す描画を書く。comctl32 の ReBar を帯を作ってから見せて大きさを替える場面と同じ形。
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

/* `slot` から始まる名前で重なるウィンドウと子 (と `nested` なら孫) を作って見せ、子を広げ、縮め、動かして壊す。 */
static void family(const char *name, int slot, DWORD style, int nested) {
    HWND top, bar;
    put(name);
    put("\r\n");
    top = make("top", slot, NULL, style, 60, 60, 400, 260);
    bar = make("bar", slot + 1, top, 0x50000000u, 0, 0, 300, 60);
    if (nested) {
        make("one", slot + 2, bar, 0x50000000u, 10, 10, 80, 30);
    }
    ShowWindow(top, 5);
    drain();
    logging = 1;
    call_begin("grow");
    step("grow", (DWORD)SetWindowPos(bar, NULL, 0, 0, 340, 70, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE));
    call_begin("shrink");
    step("shrink", (DWORD)SetWindowPos(bar, NULL, 0, 0, 260, 50, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE));
    call_begin("move");
    step("move", (DWORD)MoveWindow(bar, 5, 6, 260, 50, 1));
    logging = 0;
    DestroyWindow(top);
    drain();
}

void entry(void) {
    WNDCLASSA wc;
    HWND top, bar, one, two;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("movetree: start\r\n");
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
    call_begin("bar.grow");
    step("bar.grow", (DWORD)SetWindowPos(bar, NULL, 0, 0, 340, 70, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE));
    call_begin("bar.shrink");
    step("bar.shrink", (DWORD)SetWindowPos(bar, NULL, 0, 0, 260, 50, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE));
    call_begin("bar.move");
    step("bar.move", (DWORD)MoveWindow(bar, 5, 6, 260, 50, 1));
    call_begin("one.move");
    step("one.move", (DWORD)MoveWindow(one, 20, 12, 80, 30, 1));
    call_begin("top.move");
    step("top.move", (DWORD)MoveWindow(top, 90, 70, 400, 260, 1));
    call_begin("top.size");
    step("top.size", (DWORD)SetWindowPos(top, NULL, 0, 0, 440, 280, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE));
    /* 子の無い子を持つ親 (WS_CLIPCHILDREN の無いものと有るもの) と、WS_CLIPCHILDREN の親の子と孫。 */
    logging = 0;
    DestroyWindow(top);
    drain();
    family("lone", 4, 0x00CF0000u, 0);
    family("clip", 7, 0x02CF0000u, 0);
    family("deep", 10, 0x02CF0000u, 1);
    (void)two;
    put("movetree: end\r\n");
    ExitProcess(42);
}
