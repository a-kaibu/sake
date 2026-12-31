/*
 * 見える印のある題名の欄つきの子の SetScrollRange と SetScrollPos (user32)。
 *
 * Castle of the Winds が地図の子 (様式 0x46EC0000) に呼ぶ形。親が隠れたままと、親を見せた後の両方で、空の範囲と空でない範囲を
 * 置いて、届くメッセージ、様式、範囲、最後のエラーを書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI SetScrollRange(HWND hwnd, int bar, int min, int max, BOOL redraw);
IMPORT BOOL WINAPI GetScrollRange(HWND hwnd, int bar, int *min, int *max);
IMPORT int WINAPI SetScrollPos(HWND hwnd, int bar, int pos, BOOL redraw);
IMPORT int WINAPI GetScrollPos(HWND hwnd, int bar);

#define RAISE_SHOWN (0x0001u | 0x0002u | 0x0010u | 0x0040u)

static void state(const char *name, HWND hwnd) {
    RECT client;
    int min = -1;
    int max = -1;
    GetClientRect(hwnd, &client);
    GetScrollRange(hwnd, 1, &min, &max);
    put(name);
    put_value(" style", (DWORD)GetWindowLongA(hwnd, GWL_STYLE));
    put_value(" min", (DWORD)min);
    put_value(" max", (DWORD)max);
    put_value(" pos", (DWORD)GetScrollPos(hwnd, 1));
    put_rect(" client", &client);
    put("\r\n");
}

static void range(const char *name, HWND hwnd, int bar, int max) {
    BOOL done;
    logging = 1;
    call_begin(name);
    done = SetScrollRange(hwnd, bar, 0, max, TRUE);
    call_end(name, done);
    logging = 0;
    state(name, hwnd);
}

static void position(const char *name, HWND hwnd, int pos) {
    int old;
    logging = 1;
    call_begin(name);
    old = SetScrollPos(hwnd, 1, pos, TRUE);
    call_end(name, old);
    logging = 0;
    state(name, hwnd);
}

static void all(HWND child) {
    range("empty", child, 1, 0);
    range("empty_again", child, 1, 0);
    range("across", child, 0, 0);
    range("full", child, 1, 50);
    position("moved", child, 20);
    range("narrowed", child, 1, 10);
    range("emptied", child, 1, 0);
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    HWND pane;
    HWND child;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childscroll: start\r\n");
    wc.proc = naming_proc;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeChildScroll";
    RegisterClassA(&wc);
    name_next(0, "owner");
    owner = CreateWindowExA(0, "SakeChildScroll", "owner", 0x00CF0000u, 40, 40, 400, 300, NULL, NULL, module, NULL);
    ShowWindow(owner, 5);
    drain();
    on_screen = 1;
    name_next(1, "pane");
    pane = CreateWindowExA(0, "SakeChildScroll", "pane", 0x46800000u, 5, 5, 320, 200, owner, (HMENU)1, module, NULL);
    name_next(2, "child");
    child = CreateWindowExA(0, "SakeChildScroll", "child", 0x46EC0000u, 10, 10, 200, 120, pane, (HMENU)2, module, NULL);
    state("made", child);
    range("hidden_empty", child, 1, 0);
    SetWindowPos(child, NULL, 0, 0, 0, 0, RAISE_SHOWN);
    state("shown", child);
    all(child);
    put("childscroll: end\r\n");
    ExitProcess(42);
}
