/*
 * 子のウィンドウの中に子のウィンドウを四段まで作って壊す縦断シナリオ (user32 の CreateWindowExA・SetWindowPos・GetWindowRect・
 * ScreenToClient・GetWindow・DestroyWindow)。体験版 c02c の Inno Setup の子 trial.tmp は、隠れたウィザードの画面の中に、ページを束ねる
 * ウィンドウ (TNewNotebook) とページ (TNewNotebookPage) を交互に四段作り、それぞれに旗 0x13 の SetWindowPos を呼ぶ。
 *
 * 全てのウィンドウの手続きに届くメッセージを入れ子の深さをつけて書く (guest/winlog.h)。三段目の下で WM_NCCREATE と WM_CREATE を断る子も作る。
 * 三段目を壊すと四段目が一緒に壊れ、画面を壊すと残りが壊れる。
 */
#include "winlog.h"

IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI ScreenToClient(HWND hwnd, POINT *point);

#define WS_FORM 0x06CA0000u
#define WS_PAGE 0x46000000u

static HINSTANCE module;
static UINT refused;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    name_first(hwnd);
    if (refused != 0 && msg == refused) {
        LRESULT result = msg == WM_CREATE ? -1 : 0;
        enter(hwnd, msg, wparam, lparam);
        SetLastError(777);
        leave(hwnd, msg, lparam, result);
        return result;
    }
    return log_proc(hwnd, msg, wparam, lparam);
}

static HWND page(HWND parent, int slot, const char *name, DWORD style, int x, int y, int cx, int cy) {
    HWND window;
    RECT rect;
    call_begin(name);
    name_next(slot, name);
    window = CreateWindowExA(0, "SakePage", NULL, style, x, y, cx, cy, parent, NULL, module, NULL);
    call_end(name, window != NULL);
    if (window == NULL) {
        return NULL;
    }
    put_family(name, window);
    SetLastError(MARK);
    put_value("rect.window", (DWORD)GetWindowRect(window, &rect));
    put_screen_rect(" at", &rect);
    put_value(" to.client", (DWORD)ScreenToClient(parent, (POINT *)&rect));
    put_four(" left.top", rect.left, rect.top, 0, 0);
    put_value(" client", (DWORD)GetClientRect(window, &rect));
    put_rect(" rect", &rect);
    put_value(" error", GetLastError());
    put("\r\n");
    call_begin("keep");
    call_end("keep", (DWORD)SetWindowPos(window, NULL, 0, 0, 0, 0, 0x13u));
    return window;
}

void entry(void) {
    WNDCLASSA wc;
    HWND form;
    HWND outer;
    HWND inner;
    HWND deep;
    HWND leaf;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("nestchild: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0xB;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = (HBRUSH)16;
    wc.menu_name = NULL;
    wc.class_name = "SakeForm";
    put_value("class.form", RegisterClassA(&wc) != 0);
    wc.class_name = "SakePage";
    put_value(" class.page", RegisterClassA(&wc) != 0);
    put("\r\n");
    form = CreateWindowExA(0, "SakeForm", "SakeForm", WS_FORM, 214, 174, 596, 371, NULL, NULL, module, NULL);
    watch(0, form, "form");
    drain();
    logging = 1;
    outer = page(form, 1, "outer", WS_PAGE, 0, 0, 580, 289);
    inner = page(outer, 2, "inner", WS_PAGE, 0, 0, 580, 289);
    deep = page(inner, 3, "deep", WS_PAGE, 47, 66, 487, 219);
    leaf = page(deep, 4, "leaf", WS_PAGE | 0x10000000u, -5, 7, 487, 219);
    put_value("leaf.visible", (DWORD)IsWindowVisible(leaf));
    put("\r\n");
    refused = WM_NCCREATE;
    page(deep, 5, "nocreate", WS_PAGE, 1, 2, 3, 4);
    refused = WM_CREATE;
    page(deep, 5, "refuse", WS_PAGE, 1, 2, 3, 4);
    refused = 0;
    put_family("deep", deep);
    put_family("form", form);
    drain();
    call_begin("destroy.deep");
    call_end("destroy.deep", (DWORD)DestroyWindow(deep));
    put_family("inner", inner);
    call_begin("destroy.form");
    call_end("destroy.form", (DWORD)DestroyWindow(form));
    put_value("alive outer", (DWORD)IsWindow(outer));
    put_value(" inner", (DWORD)IsWindow(inner));
    put_value(" leaf", (DWORD)IsWindow(leaf));
    put("\r\n");
    drain();
    put("nestchild: end\r\n");
    ExitProcess(42);
}
