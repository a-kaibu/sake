/*
 * 見える持ち主のある隠れたポップアップの子への SetFocus。持ち主とポップアップと子に届くメッセージ (guest/winlog.h) と、
 * 活性・フォーカスのウィンドウを書く。comctl32 の持ち主のある PropertySheet がダイアログを見せる前にする形。持ち主を
 * 無効にした場合と、有効のままの場合を順に問う。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);

static HINSTANCE module;

/* WM_NCACTIVATE の引数は、起こしたプロセスがその時に前面かで変わることがある最初の活性化では書かない。 */
static HWND make(const char *name, int slot, HWND parent, DWORD style) {
    HWND window;
    name_next(slot, name);
    window = CreateWindowExA(0, "SakeHidOwner", name, style, 60, 60, 300, 200, parent, NULL, module, NULL);
    put_value(name, window != NULL);
    put("\r\n");
    return window;
}

static void focus(const char *name, HWND window) {
    HWND answer;
    DWORD error;
    call_begin(name);
    answer = SetFocus(window);
    error = GetLastError();
    depth--;
    put(name);
    put_window(" answer", answer);
    put_value(" error", error);
    put_window(" active", GetActiveWindow());
    put_window(" focus", GetFocus());
    put("\r\n");
    drain();
}

static void round(const char *label, BOOL disable, int base) {
    HWND owner, popup, child;
    logging = 0;
    put(label);
    put("\r\n");
    owner = make("owner", base, NULL, 0x00CF0000u);
    ShowWindow(owner, 5);
    drain();
    if (disable) {
        /* フォーカスのある窓は先に外してから止める。 */
        SetFocus(NULL);
        EnableWindow(owner, FALSE);
    }
    popup = make("popup", base + 1, owner, 0x80000000u);
    child = make("child", base + 2, popup, 0x50000000u);
    drain();
    put_window("before active", GetActiveWindow());
    put_window(" focus", GetFocus());
    put("\r\n");
    logging = 1;
    focus("focus.child", child);
    focus("focus.again", child);
    logging = 0;
    DestroyWindow(owner);
    drain();
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("hidowner: start\r\n");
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
    wc.class_name = "SakeHidOwner";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    on_screen = 1;
    watched_by_others = 1;
    round("disabled", TRUE, 0);
    round("enabled", FALSE, 3);
    put("hidowner: end\r\n");
    ExitProcess(42);
}
