/*
 * 見えるウィンドウの中のゲストのクラスの子を、見せる・隠す・見せたまま作る・見えるまま壊す縦断シナリオ (user32 の ShowWindow・UpdateWindow・
 * CreateWindowExA・DestroyWindow)。体験版 7766 (Liar-soft) は、ロゴの動画を映した子のウィンドウを、動画を閉じた後に隠す。
 *
 * 枠の無いポップアップを見せ、その中の子に届くメッセージと親に届くメッセージを入れ子の深さをつけて全て書く (guest/winlog.h)。見えるウィンドウには
 * 他のプロセスが題名を読みに来て、その度に最後のエラーが変わるので、最後のエラーは書かない。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);

#define SW_HIDE 0
#define SW_SHOW 5

static HINSTANCE module;
static HWND parent;

static HWND child(int slot, const char *name, DWORD style, int x) {
    HWND window;
    call_begin(name);
    name_next(slot, name);
    window = CreateWindowExA(0, "SakeShownPanel", NULL, style, x, 20, 50, 40, parent, (HMENU)7, module, NULL);
    call_end(name, window != NULL);
    drain();
    return window;
}

static void show(const char *name, HWND window, int command) {
    call_begin(name);
    call_end(name, (DWORD)ShowWindow(window, command));
}

void entry(void) {
    WNDCLASSA wc;
    HWND first;
    HWND second;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childshow: start\r\n");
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
    wc.class_name = "SakeShowingParent";
    put_value("class.parent", RegisterClassA(&wc) != 0);
    put("\r\n");
    wc.class_name = "SakeShownPanel";
    put_value("class.child", RegisterClassA(&wc) != 0);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeShowingParent", "SakeShowingParent", 0x80000000u, 100, 60, 200, 150, NULL, NULL, module, NULL);
    watch(0, parent, "parent");
    ShowWindow(parent, SW_SHOW);
    drain();
    logging = 1;
    watched_by_others = 1;
    first = child(1, "first", 0x40000000u, 10);
    show("show", first, SW_SHOW);
    put_family("shown", first);
    drain();
    show("show.again", first, SW_SHOW);
    drain();
    show("hide", first, SW_HIDE);
    put_family("hidden", first);
    drain();
    show("hide.again", first, SW_HIDE);
    drain();
    show("update.show", first, SW_SHOW);
    call_begin("update");
    call_end("update", (DWORD)UpdateWindow(first));
    drain();
    second = child(2, "second", 0x50000000u, 80);
    show("second.hide", second, SW_HIDE);
    drain();
    show("second.show", second, SW_SHOW);
    drain();
    call_begin("destroy.second");
    call_end("destroy.second", (DWORD)DestroyWindow(second));
    drain();
    call_begin("destroy.parent");
    call_end("destroy.parent", (DWORD)DestroyWindow(parent));
    drain();
    put("childshow: end\r\n");
    ExitProcess(42);
}
