/*
 * 題名の欄のある重なるウィンドウを作る間に最後のエラーが 0 になる時を分ける縦断シナリオ (user32 の CreateWindowExA)。
 * guest/menu.golden では WM_NCCREATE の後・WM_NCCALCSIZE の前に 0 になり、guest/menuicon.golden では WM_NCCALCSIZE の中の
 * WM_UAHINITMENU の前に 0 になった (ウィンドウの左上が違う)。
 *
 * NScripter の様式のウィンドウを、メニューつきと無しで、左上 (12,-1)・(0,0)・(12,0)・(0,-1) に作り、各メッセージで手続きに
 * 入ったときと既定の処理の後の最後のエラーを書く。続けて、一つ目を壊す前に二つ目を作る (スレッドに他のウィンドウがある
 * ときの作成と破棄) と、題名の欄の無いポップアップ。各 CreateWindowExA と DestroyWindow の前に最後のエラーを 1234 にし、
 * 後の最後のエラーも書く。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);

#define WS_NSCRIPTER 0x02CA0000u
#define MARK 1234u
#define WS_POPUP 0x80000000u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    DWORD entered = GetLastError();
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    put_value("  msg", msg < 0xC000u ? msg : 0xC000u);
    put_value(" entered", entered);
    put_value(" left", GetLastError());
    put("\r\n");
    return result;
}

static HWND create(const char *name, HINSTANCE module, DWORD style, int x, int y, BOOL with_menu) {
    HWND window;
    HMENU menu = with_menu ? LoadMenuA(module, "IDR_MENU") : NULL;
    put(name);
    put(".create\r\n");
    SetLastError(MARK);
    window = CreateWindowExA(0, "SakeCreateErr", "menu", style, x, y, 656, 539, NULL, menu, module, NULL);
    put_value(name, window != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    return window;
}

static void destroy(const char *name, HWND window) {
    BOOL done;
    put(name);
    put(".destroy\r\n");
    SetLastError(MARK);
    done = DestroyWindow(window);
    put_value(name, (DWORD)done);
    put_value(" destroy_error", GetLastError());
    put("\r\n");
}

static void make(const char *name, HINSTANCE module, int x, int y, BOOL with_menu) {
    destroy(name, create(name, module, WS_NSCRIPTER, x, y, with_menu));
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND first;
    HWND second;
    HWND make_popup;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("createerr: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeCreateErr";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    make("menu.12.m1", module, 12, -1, TRUE);
    make("menu.0.0", module, 0, 0, TRUE);
    make("menu.12.0", module, 12, 0, TRUE);
    make("menu.0.m1", module, 0, -1, TRUE);
    make("menu.12.m1.again", module, 12, -1, TRUE);
    make("plain.12.m1", module, 12, -1, FALSE);
    make("plain.0.0", module, 0, 0, FALSE);
    first = create("first", module, WS_NSCRIPTER, 0, 0, FALSE);
    second = create("second", module, WS_NSCRIPTER, 0, 0, FALSE);
    destroy("first", first);
    destroy("second", second);
    make_popup = create("popup", module, WS_POPUP, 0, 0, FALSE);
    destroy("popup", make_popup);
    put("createerr: end\r\n");
    ExitProcess(42);
}
