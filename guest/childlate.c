/*
 * 見えるウィンドウの中の隠れた子ウィンドウの縦断シナリオ (user32 の CreateWindowExA・SetWindowPos・InvalidateRect・DestroyWindow)。
 * 古い体験版 (9ecf の Delphi のフォーム) は、フォームを見せた後にも子を作る。
 *
 * 枠の無いポップアップを見せ、その中に隠れた子を二つ作り、並びを替え、描き直しを求め、一つを壊し、残りを親と一緒に壊す。親と子の手続きに
 * 届くメッセージを入れ子の深さをつけて全て書く (guest/winlog.h)。見えるウィンドウには他のプロセスが題名を読みに来て、その度に最後の
 * エラーが変わるので、最後のエラーと題名の問い合わせは書かない (子の最後のエラーは guest/childwin.c が隠れた親で書く)。
 */
#include "winlog.h"

IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);

#define SWP_ORDER 0x13u
#define SW_SHOW 5

static HINSTANCE module;

static HWND child(HWND parent, int slot, const char *name, DWORD style) {
    HWND window;
    call_begin(name);
    name_next(slot, name);
    window = CreateWindowExA(0, "SakePanel", NULL, style, 10, 20, 50, 40, parent, (HMENU)7, module, NULL);
    call_end(name, window != NULL);
    return window;
}

static void order(const char *name, HWND window, HWND after, HWND parent) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(window, after, 0, 0, 0, 0, SWP_ORDER));
    put_window("top child", GetWindow(parent, GW_CHILD));
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    HWND parent;
    HWND first;
    HWND second;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childlate: start\r\n");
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
    wc.class_name = "SakeShownParent";
    put_value("class.parent", RegisterClassA(&wc) != 0);
    put("\r\n");
    wc.class_name = "SakePanel";
    put_value("class.child", RegisterClassA(&wc) != 0);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeShownParent", "SakeShownParent", 0x80000000u, 100, 60, 200, 150, NULL, NULL, module, NULL);
    watch(0, parent, "parent");
    ShowWindow(parent, SW_SHOW);
    drain();
    logging = 1;
    watched_by_others = 1;
    first = child(parent, 1, "first", 0x40000000u);
    second = child(parent, 2, "second", 0x40000000u);
    put_family("first", first);
    drain();
    order("second.top", second, (HWND)0, parent);
    order("second.top.again", second, (HWND)0, parent);
    order("second.bottom", second, (HWND)1, parent);
    call_begin("invalidate");
    call_end("invalidate", (DWORD)InvalidateRect(first, NULL, TRUE));
    drain();
    call_begin("destroy.second");
    call_end("destroy.second", (DWORD)DestroyWindow(second));
    drain();
    call_begin("destroy.parent");
    call_end("destroy.parent", (DWORD)DestroyWindow(parent));
    drain();
    put("childlate: end\r\n");
    ExitProcess(42);
}
