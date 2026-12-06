/*
 * 最初の SM_CXSIZE の準備を AdjustWindowRect で済ませた後に、IDI_APPLICATION のアイコンのクラスでプロセスの最初の重なる
 * ウィンドウを作る間の最後のエラーの縦断シナリオ (user32 の CreateWindowExA)。guest/iconerr.golden では二つ目からの
 * IDI_APPLICATION のクラスの重なるウィンドウが ERROR_INVALID_HANDLE (6) になり、guest/iconfirst.golden (準備がまだ)
 * ではプロセスで最初のウィンドウは 0 になった。
 *
 * AdjustWindowRect の後の最後のエラーを書き、LoadIconA(NULL, IDI_APPLICATION) のクラスを登録して、最後のエラーを
 * 1234 にして NScripter の様式の重なるウィンドウを作り、各メッセージの最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI AdjustWindowRect(RECT *rect, DWORD style, BOOL menu);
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
    RECT rect;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("iconadjust: start\r\n");
    module = GetModuleHandleA(NULL);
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
    wc.icon = LoadIconA(NULL, (LPCSTR)32512);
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
    put("iconadjust: end\r\n");
    ExitProcess(42);
}
