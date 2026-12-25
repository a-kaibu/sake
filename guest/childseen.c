/*
 * 見えるウィンドウの中で、見える子ウィンドウを作り、隠し、見せ、大きさを変え、壊す縦断シナリオ (user32 の CreateWindowExA・ShowWindow・
 * MoveWindow・DestroyWindow)。体験版 206195984562 は、見せたダイアログの中で HTML の部品が文書のウィンドウを見せたまま作る。
 *
 * 枠の無いポップアップを見せ、その中に背景のブラシのある子 (panel)、その中を覆う背景のブラシの無い孫 (view) を作る。親・子・孫の手続きに
 * 届くメッセージを全て書き (guest/winlog.h)、一つ行う度にメッセージを取り出す。見えるウィンドウには他の
 * プロセスが題名を読みに来るので、最後のエラーと題名の問い合わせは書かない。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);

#define SW_HIDE 0
#define SW_SHOW 5

static HINSTANCE module;
static HWND parent;
static HWND panel;
static HWND view;

static void register_class(const char *name, HBRUSH background) {
    WNDCLASSA wc;
    wc.style = 0;
    wc.proc = naming_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = background;
    wc.menu_name = NULL;
    wc.class_name = name;
    put_value(name, RegisterClassA(&wc) != 0);
    put("\r\n");
}

static HWND child(int slot, const char *name, const char *class_name, DWORD style, int x, int y, int cx, int cy, HWND above) {
    HWND window;
    call_begin(name);
    name_next(slot, name);
    window = CreateWindowExA(0, class_name, NULL, style, x, y, cx, cy, above, (HMENU)7, module, NULL);
    call_end(name, window != NULL);
    return window;
}

static void show(const char *name, HWND hwnd, int how) {
    call_begin(name);
    call_end(name, (DWORD)ShowWindow(hwnd, how));
    drain();
}

static void move(const char *name, HWND hwnd, int x, int y, int cx, int cy) {
    call_begin(name);
    call_end(name, (DWORD)MoveWindow(hwnd, x, y, cx, cy, TRUE));
    drain();
}

static void destroy(const char *name, HWND hwnd) {
    call_begin(name);
    call_end(name, (DWORD)DestroyWindow(hwnd));
    drain();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childseen: start\r\n");
    module = GetModuleHandleA(NULL);
    register_class("SakeSeenParent", (HBRUSH)6);
    register_class("SakeSeenPanel", (HBRUSH)6);
    register_class("SakeSeenView", NULL);
    parent = CreateWindowExA(0, "SakeSeenParent", "SakeSeenParent", 0x80000000u, 100, 60, 200, 150, NULL, NULL, module, NULL);
    watch(0, parent, "parent");
    ShowWindow(parent, SW_SHOW);
    drain();
    logging = 1;
    watched_by_others = 1;
    panel = child(1, "panel", "SakeSeenPanel", 0x50000000u, 10, 20, 100, 80, parent);
    drain();
    view = child(2, "view", "SakeSeenView", 0x56000000u, 0, 0, 100, 80, panel);
    put_family("view", view);
    drain();
    show("view.hide", view, SW_HIDE);
    show("view.show", view, SW_SHOW);
    show("view.again", view, SW_SHOW);
    move("view.shrink", view, 0, 0, 60, 80);
    move("view.grow", view, 0, 0, 100, 80);
    show("panel.hide", panel, SW_HIDE);
    show("panel.show", panel, SW_SHOW);
    destroy("view.destroy", view);
    view = child(2, "view", "SakeSeenView", 0x56010000u, 0, 0, 100, 80, panel);
    drain();
    destroy("panel.destroy", panel);
    /* 前面かどうかで変わる親の破棄は書かない (guest/showframed.c と childnest.c が書く)。 */
    logging = 0;
    DestroyWindow(parent);
    put("childseen: end\r\n");
    ExitProcess(42);
}
