/*
 * 見えるウィンドウの中の子のコントロール (ボタン・Static・一行の Edit) を問うゲスト (user32 の CreateWindowExA・ShowWindow・DestroyWindow)。
 *
 * 枠の無いポップアップを見せ、その中に WS_VISIBLE のコントロールと隠れたコントロールを作り、隠し、見せ、壊す。親の手続きが受ける
 * メッセージを入れ子の深さをつけて全て書く (guest/winlog.h)。DC とブラシのハンドルは実行ごとに変わるので、色を問うメッセージは
 * コントロールの番号で書く。見えるウィンドウには他のプロセスが題名を読みに来るので、最後のエラーは書かない。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);

#define WM_CTLCOLORBTN 0x0135u
#define WM_CTLCOLORSTATIC 0x0138u
#define WM_CTLCOLOREDIT 0x0133u
#define SW_HIDE 0
#define SW_SHOW 5

static HINSTANCE module;
static HWND parent;

static LRESULT CALLBACK parent_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    name_first(hwnd);
    if (unlogged(msg, lparam)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    if (msg == WM_CTLCOLORBTN || msg == WM_CTLCOLORSTATIC || msg == WM_CTLCOLOREDIT) {
        indent();
        put_window("proc", hwnd);
        put_value(" msg", msg);
        put_value(" dc", wparam != 0);
        put_value(" control", (DWORD)GetDlgCtrlID((HWND)lparam));
        put("\r\n");
        depth++;
    } else {
        enter(hwnd, msg, wparam, lparam);
    }
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    if (msg == WM_CTLCOLORBTN || msg == WM_CTLCOLORSTATIC || msg == WM_CTLCOLOREDIT) {
        result = result != 0;
        leave(hwnd, msg, lparam, result);
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    leave(hwnd, msg, lparam, result);
    return result;
}

static HWND control(const char *name, const char *class_name, const char *text, DWORD style, int x, int y, int id) {
    HWND window;
    call_begin(name);
    window = CreateWindowExA(0, class_name, text, style, x, y, 60, 20, parent, (HMENU)id, module, NULL);
    call_end(name, window != NULL);
    put_family(name, window);
    put_window("focus", GetFocus());
    put("\r\n");
    drain();
    return window;
}

static void show(const char *name, HWND window, int command) {
    call_begin(name);
    call_end(name, (DWORD)ShowWindow(window, command));
    drain();
}

static void destroy(const char *name, HWND window) {
    call_begin(name);
    call_end(name, (DWORD)DestroyWindow(window));
    drain();
}

void entry(void) {
    WNDCLASSA wc;
    HWND button;
    HWND label;
    HWND hidden;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shownctl: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = parent_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = (HBRUSH)16;
    wc.menu_name = NULL;
    wc.class_name = "SakeControlParent";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeControlParent", "SakeControlParent", 0x80000000u, 100, 60, 200, 150, NULL, NULL, module, NULL);
    watch(0, parent, "parent");
    ShowWindow(parent, SW_SHOW);
    drain();
    logging = 1;
    watched_by_others = 1;
    button = control("button", "BUTTON", "Push", 0x50000000u, 10, 10, 1);
    label = control("label", "STATIC", "Name", 0x50000000u, 80, 10, 2);
    hidden = control("hidden", "BUTTON", "Later", 0x40000000u, 10, 40, 3);
    show("hidden.show", hidden, SW_SHOW);
    show("button.hide", button, SW_HIDE);
    show("button.show", button, SW_SHOW);
    show("label.hide", label, SW_HIDE);
    destroy("button.destroy", button);
    destroy("label.destroy", label);
    destroy("hidden.destroy", hidden);
    logging = 0;
    DestroyWindow(parent);
    put("shownctl: end\r\n");
    ExitProcess(42);
}
