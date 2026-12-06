/*
 * プロセスで最初の SM_CXSIZE の準備 (重なるウィンドウの CreateWindowExA・AdjustWindowRect・GetSystemMetrics(SM_CXSIZE)
 * が共にし、最後のエラーを 0 にする。guest/onceadjustex・oncemetrics.golden) を、AdjustWindowRectEx も共にするかの縦断
 * シナリオ (user32)。
 *
 * 最後のエラーを 1234 にして AdjustWindowRectEx (WS_EX_WINDOWEDGE) を呼び、後の最後のエラーを書く。次に最後のエラーを
 * 1234 にして NScripter の様式の重なるウィンドウを作り、各メッセージの最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);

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
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("onceadjustex: start\r\n");
    module = GetModuleHandleA(NULL);
    rect.left = 0;
    rect.top = 0;
    rect.right = 640;
    rect.bottom = 480;
    SetLastError(MARK);
    put_value("pre.adjustex", (DWORD)AdjustWindowRectEx(&rect, WS_NSCRIPTER, FALSE, 0x100u));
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
    put("onceadjustex: end\r\n");
    ExitProcess(42);
}
