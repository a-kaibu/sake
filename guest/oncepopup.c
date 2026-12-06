/*
 * プロセスで最初のウィンドウがポップアップのとき、最初の SM_CXSIZE の準備 (重なるウィンドウの CreateWindowExA・
 * AdjustWindowRect・GetSystemMetrics(SM_CXSIZE) が共にし、最後のエラーを 0 にする) をポップアップの作成が済ませるかの
 * 縦断シナリオ (user32)。
 *
 * 最後のエラーを 1234 にしてポップアップを作って壊し、各メッセージで手続きに入ったときと既定の処理の後の最後の
 * エラーを書く。次に最後のエラーを 1234 にして NScripter の様式の重なるウィンドウを作る (準備がまだなら
 * WM_GETMINMAXINFO の前に 0 になる)。
 */
#include "out.h"
#include "user.h"

#define WS_POPUP 0x80000000u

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
    HWND popup;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncepopup: start\r\n");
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
    wc.class_name = "SakeOnce";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    SetLastError(MARK);
    popup = CreateWindowExA(0, "SakeOnce", "popup", WS_POPUP, 0, 0, 320, 240, NULL, NULL, module, NULL);
    put_value("popup", popup != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("popup.destroy", (DWORD)DestroyWindow(popup));
    put_value(" error", GetLastError());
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
    put("oncepopup: end\r\n");
    ExitProcess(42);
}
