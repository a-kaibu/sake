/*
 * 隠れた親の中の隠れた子を SetWindowPos(HWND_TOP, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_SHOWWINDOW) で
 * 一番上に見せる (user32)。
 *
 * Castle of the Winds がゲームの始めに呼ぶ形。見える本体の中の隠れた子 (様式 0x46800000) に二つの子を作り、下にある方を
 * 見せながら上へ上げて、届くメッセージ、兄弟の並び、見えるかどうかを書く。続けてもう片方を上げ、最後に、もう一番上で見える印の
 * ある子にも同じ呼び方をする。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT command);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);

#define RAISE_SHOWN (0x0001u | 0x0002u | 0x0010u | 0x0040u)

static void state(const char *name, HWND pane, HWND first, HWND second) {
    HWND child;
    put(name);
    for (child = GetWindow(pane, 5); child != NULL; child = GetWindow(child, 2)) {
        put_window(" child", child);
    }
    put_value(" first_style", (DWORD)GetWindowLongA(first, GWL_STYLE));
    put_value(" second_style", (DWORD)GetWindowLongA(second, GWL_STYLE));
    put_value(" first_visible", (DWORD)IsWindowVisible(first));
    put("\r\n");
}

static void raise(const char *name, HWND hwnd) {
    BOOL done;
    logging = 1;
    call_begin(name);
    done = SetWindowPos(hwnd, NULL, 0, 0, 0, 0, RAISE_SHOWN);
    call_end(name, done);
    logging = 0;
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    HWND pane;
    HWND first;
    HWND second;
    HWND tray;
    HWND lone;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childraise: start\r\n");
    wc.proc = naming_proc;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeChildRaise";
    RegisterClassA(&wc);
    name_next(0, "owner");
    owner = CreateWindowExA(0, "SakeChildRaise", "owner", 0x00CF0000u, 40, 40, 400, 300, NULL, NULL, module, NULL);
    ShowWindow(owner, 5);
    drain();
    on_screen = 1;
    name_next(1, "pane");
    pane = CreateWindowExA(0, "SakeChildRaise", "pane", 0x46800000u, 5, 5, 320, 200, owner, (HMENU)1, module, NULL);
    name_next(2, "first");
    first = CreateWindowExA(0, "SakeChildRaise", "first", 0x46CC0000u, 10, 10, 200, 120, pane, (HMENU)2, module, NULL);
    name_next(3, "second");
    second = CreateWindowExA(0, "SakeChildRaise", "second", 0x46CC0000u, 30, 30, 200, 120, pane, (HMENU)3, module, NULL);
    state("made", pane, first, second);
    raise("second_hidden", second);
    state("after", pane, first, second);
    raise("first_top", first);
    state("after", pane, first, second);
    raise("first_again", first);
    state("after", pane, first, second);
    /* A child without siblings, hidden in a hidden parent. */
    name_next(4, "tray");
    tray = CreateWindowExA(0, "SakeChildRaise", "tray", 0x46800000u, 40, 30, 320, 200, owner, (HMENU)4, module, NULL);
    name_next(5, "lone");
    lone = CreateWindowExA(0, "SakeChildRaise", "lone", 0x46CC0000u, 10, 10, 200, 120, tray, (HMENU)5, module, NULL);
    raise("lone", lone);
    state("after_lone", tray, lone, lone);
    /* The bordered parents themselves, inside the visible window. */
    raise("tray_shown", tray);
    state("after_tray", owner, tray, pane);
    raise("pane_shown", pane);
    state("after_pane", owner, tray, pane);
    put("childraise: end\r\n");
    ExitProcess(42);
}
