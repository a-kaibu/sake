/*
 * IDI_APPLICATION のアイコンのクラスでプロセスの最初の重なるウィンドウを作る間の最後のエラーの縦断シナリオ (user32 の
 * CreateWindowExA)。guest/iconerr.golden では、プロセスで最初のウィンドウは WM_GETMINMAXINFO に入る前に最後のエラーが
 * 0 になり、二つ目からの IDI_APPLICATION のクラスの重なるウィンドウは ERROR_INVALID_HANDLE (6) になった。両方が重なる
 * ときの順 (guest/showframed.c と同じ) を測る。
 *
 * 最後のエラーを 1234 にして LoadIconA(NULL, IDI_APPLICATION) を呼び、後の最後のエラーを書く。そのアイコンのクラスを
 * 登録し、最後のエラーを 1234 にして NScripter の様式の重なるウィンドウを作り、各メッセージで手続きに入ったときと既定の
 * 処理の後の最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);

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
    HICON icon;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("iconfirst: start\r\n");
    module = GetModuleHandleA(NULL);
    SetLastError(MARK);
    icon = LoadIconA(NULL, (LPCSTR)32512);
    put_value("pre.icon", icon != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = icon;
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
    put("iconfirst: end\r\n");
    ExitProcess(42);
}
