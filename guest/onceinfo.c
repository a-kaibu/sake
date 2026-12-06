/*
 * プロセスで最初の SM_CXSIZE の準備 (最後のエラーを 0 にする。AdjustWindowRect・GetSystemMetrics(SM_CXSIZE)・
 * 重なるウィンドウの CreateWindowExA が共にする。guest/onceinfo・oncemetrics・createerr.golden) を、NScripter と
 * guest/menu.c が先に呼ぶ user32 の関数が済ませないかの縦断シナリオ。
 *
 * LoadAcceleratorsA・LoadMenuA・GetMenuItemCount・GetSubMenu・GetMenuItemID・GetMenuState を、それぞれ最後のエラーを
 * 1234 にして呼び、後の最後のエラーを書く。次に AdjustWindowRect (準備がまだなら最後のエラーが 0 になる) と、
 * NScripter の様式の重なるウィンドウを作り、各メッセージで手続きに入ったときと既定の処理の後の最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI AdjustWindowRect(RECT *rect, DWORD style, BOOL menu);
IMPORT HANDLE WINAPI LoadAcceleratorsA(HINSTANCE instance, LPCSTR name);
IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT HMENU WINAPI GetSubMenu(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);

#define WS_NSCRIPTER 0x02CA0000u
#define MARK 1234u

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

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND window;
    RECT rect;
    HMENU menu;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("onceinfo: start\r\n");
    module = GetModuleHandleA(NULL);
    SetLastError(MARK);
    put_value("pre.accel", LoadAcceleratorsA(module, "SAKEACC") != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    menu = LoadMenuA(module, "IDR_MENU");
    put_value("pre.menu", menu != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("pre.count", (DWORD)GetMenuItemCount(menu));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("pre.sub", GetSubMenu(menu, 0) != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("pre.id", GetMenuItemID(menu, 5));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("pre.state", GetMenuState(menu, 0, 0x400u));
    put_value(" error", GetLastError());
    put("\r\n");
    rect.left = 0;
    rect.top = 0;
    rect.right = 640;
    rect.bottom = 480;
    SetLastError(MARK);
    put_value("pre.adjust", (DWORD)AdjustWindowRect(&rect, WS_NSCRIPTER, TRUE));
    put_value(" error", GetLastError());
    put("\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeOnce";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    SetLastError(MARK);
    window = CreateWindowExA(0, "SakeOnce", "once", WS_NSCRIPTER, 0, 0, 656, 539, NULL, NULL, module, NULL);
    put_value("window", window != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("destroy", (DWORD)DestroyWindow(window));
    put_value(" error", GetLastError());
    put("\r\n");
    put("onceinfo: end\r\n");
    ExitProcess(42);
}
