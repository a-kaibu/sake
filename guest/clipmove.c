/*
 * 見えるウィンドウの中の隠れた子を MoveWindow で動かし、ShowWindow の SW_SHOW でない指定で見せる縦断シナリオ (user32 の MoveWindow・ShowWindow・
 * UpdateWindow)。16 ビットの SkiFree は、主のウィンドウを見せた後で、得点の欄の子を動かし、SW_SHOWNORMAL で見せる。
 *
 * WS_CLIPCHILDREN の枠の無いポップアップを見せ、その中の隠れた二つの子を動かしてから見せる。届くメッセージは入れ子の深さをつけて全て書く
 * (guest/winlog.h)。見えるウィンドウには他のプロセスが題名を読みに来て、その度に最後のエラーが変わるので、最後のエラーは書かない。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int width, int height, BOOL repaint);

#define SW_HIDE 0
#define SW_SHOWNORMAL 1
#define SW_SHOWNOACTIVATE 4
#define SW_SHOWNA 8
#define SW_RESTORE 9
#define SW_SHOWDEFAULT 10
#define WS_CHILD 0x40000000u

static HINSTANCE module;
static HWND parent;

static HWND child(int slot, const char *name, int x) {
    HWND window;
    call_begin(name);
    name_next(slot, name);
    window = CreateWindowExA(0, "SakeMovedPanel", NULL, WS_CHILD, x, 20, 50, 40, parent, (HMENU)7, module, NULL);
    call_end(name, window != NULL);
    drain();
    return window;
}

static void move(const char *name, HWND window, int x, int y, int width, int height, BOOL repaint) {
    call_begin(name);
    call_end(name, (DWORD)MoveWindow(window, x, y, width, height, repaint));
    put_family(name, window);
    drain();
}

static void show(const char *name, HWND window, int command) {
    call_begin(name);
    call_end(name, (DWORD)ShowWindow(window, command));
    put_family(name, window);
    drain();
}

void entry(void) {
    static const struct { const char *name; int command; } WAYS[] = {
        {"noactivate", SW_SHOWNOACTIVATE}, {"na", SW_SHOWNA}, {"restore", SW_RESTORE}, {"default", SW_SHOWDEFAULT}, {"normal", SW_SHOWNORMAL},
    };
    WNDCLASSA wc;
    HWND first;
    HWND second;
    unsigned int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childmove: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = naming_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeMovingParent";
    put_value("class.parent", RegisterClassA(&wc) != 0);
    put("\r\n");
    wc.class_name = "SakeMovedPanel";
    put_value("class.child", RegisterClassA(&wc) != 0);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeMovingParent", "SakeMovingParent", 0x82000000u, 100, 60, 300, 200, NULL, NULL, module, NULL);
    watch(0, parent, "parent");
    ShowWindow(parent, 5);
    drain();
    logging = 1;
    watched_by_others = 1;
    first = child(1, "first", 0);
    second = child(2, "second", 100);
    move("move", first, 180, 0, 90, 60, 1);
    move("move.same", first, 180, 0, 90, 60, 1);
    move("move.quiet", first, 170, 5, 90, 60, 0);
    move("move.flat", first, 170, 5, 90, -4, 1);
    move("move.back", first, 180, 0, 90, 60, 1);
    show("normal", first, SW_SHOWNORMAL);
    show("normal.again", first, SW_SHOWNORMAL);
    call_begin("update");
    call_end("update", (DWORD)UpdateWindow(first));
    drain();
    for (i = 0; i < sizeof WAYS / sizeof WAYS[0]; i++) {
        show("hide", first, SW_HIDE);
        show(WAYS[i].name, first, WAYS[i].command);
    }
    show("second.normal", second, SW_SHOWNORMAL);
    put("childmove: end\r\n");
    ExitProcess(42);
}
