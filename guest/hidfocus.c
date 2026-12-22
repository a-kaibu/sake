/*
 * 活性のウィンドウの無いスレッドで、隠れたポップアップの中の子へ SetFocus で直にフォーカスを当てる縦断シナリオ。体験版
 * 206195984562 (WinRAR の自己解凍書庫) は、まだ見せていないダイアログの中の HTML の部品にこうしてフォーカスを当てる。
 *
 * 隠れたまま活性になるまでに親と子へ届くメッセージ (guest/winlog.h) と、SetFocus の答え、フォーカスのウィンドウ、壊すときのメッセージを書く。WM_WINDOWPOSCHANGED は、他のプロセスのウィンドウとの重なりが変わったときだけ届くので書かない。
 */
#include "winlog.h"

IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);

static HWND parent;
static HWND child;

static LRESULT WINAPI focus_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return msg == WM_WINDOWPOSCHANGED ? DefWindowProcA(hwnd, msg, wparam, lparam) : naming_proc(hwnd, msg, wparam, lparam);
}

static void focus(const char *call, HWND hwnd) {
    HWND before;
    call_begin(call);
    before = SetFocus(hwnd);
    call_end(call, before != NULL);
    put_window("before", before);
    put_window(" focus", GetFocus());
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("hidfocus: start\r\n");
    wc.style = 0;
    wc.proc = focus_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = (HBRUSH)6;
    wc.menu_name = NULL;
    wc.class_name = "SakeHiddenFocus";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeHiddenFocus", "SakeHiddenFocus", 0x80C00000u, 100, 60, 640, 480, NULL, NULL, module, NULL);
    watch(0, parent, "parent");
    child = CreateWindowExA(0, "SakeHiddenFocus", NULL, 0x40000000u, 10, 20, 200, 100, parent, NULL, module, NULL);
    watch(1, child, "child");
    drain();
    logging = 1;
    focus("focus.child", child);
    focus("focus.parent", parent);
    focus("focus.child.again", child);
    call_begin("destroy");
    call_end("destroy", (DWORD)DestroyWindow(parent));
    put_window("focus", GetFocus());
    put("\r\n");
    put("hidfocus: end\r\n");
    ExitProcess(42);
}
