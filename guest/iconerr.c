/*
 * アイコンを持つクラスのウィンドウを作る間の最後のエラーの縦断シナリオ (user32 の CreateWindowExA)。
 * guest/menuicon.golden では、IDI_APPLICATION のクラスのウィンドウ (プロセスで三つ目) の WM_GETMINMAXINFO に入ったときの
 * 最後のエラーが ERROR_INVALID_HANDLE (6) だった (アイコンの無いクラスは呼ぶ前の値のまま)。
 *
 * NScripter は実行ファイルの資源のアイコンのクラスでプロセスの最初のウィンドウを作る。ここでは、資源のアイコン
 * (MAINICON) のクラス・IDI_APPLICATION のクラス・アイコンの無いクラスを登録し、プロセスで最初のウィンドウ
 * (資源のアイコン)、二つ目 (同じ)、IDI_APPLICATION、アイコン無し、各ポップアップを作る。各 CreateWindowExA と
 * DestroyWindow の前に最後のエラーを 1234 にし、各メッセージで手続きに入ったときと既定の処理の後の最後のエラー、
 * 作った後の最後のエラーを書く。LoadIconA の後の最後のエラーも書く。
 */
#include "out.h"
#include "user.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);

#define WS_NSCRIPTER 0x02CA0000u
#define WS_POPUP 0x80000000u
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
    put_value(" wparam", (DWORD)wparam);
    put_value(" entered", entered);
    put_value(" left", GetLastError());
    put("\r\n");
    return result;
}

static HICON load(const char *name, HINSTANCE module, LPCSTR resource) {
    HICON icon;
    SetLastError(MARK);
    icon = LoadIconA(module, resource);
    put_value(name, icon != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    return icon;
}

static void register_class(const char *name, HINSTANCE module, HICON icon) {
    WNDCLASSA wc;
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = icon;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = name;
    SetLastError(MARK);
    put_value(name, RegisterClassA(&wc) != 0);
    put_value(" error", GetLastError());
    put("\r\n");
}

static HWND create(const char *name, const char *class_name, HINSTANCE module, DWORD style) {
    HWND window;
    put(name);
    put(".create\r\n");
    SetLastError(MARK);
    window = CreateWindowExA(0, class_name, "icon", style, 0, 0, 656, 539, NULL, NULL, module, NULL);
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

void entry(void) {
    HINSTANCE module;
    HWND first;
    HWND second;
    HWND system;
    HWND plain;
    HWND system_popup;
    HWND resource_popup;
    HWND plain_popup;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("iconerr: start\r\n");
    module = GetModuleHandleA(NULL);
    register_class("SakeIconRes", module, load("load.res", module, "MAINICON"));
    register_class("SakeIconSys", module, load("load.sys", NULL, (LPCSTR)32512));
    load("load.sys.again", NULL, (LPCSTR)32512);
    load("load.res.again", module, "MAINICON");
    register_class("SakeIconNone", module, NULL);
    first = create("first", "SakeIconRes", module, WS_NSCRIPTER);
    second = create("second", "SakeIconRes", module, WS_NSCRIPTER);
    system = create("system", "SakeIconSys", module, WS_NSCRIPTER);
    plain = create("plain", "SakeIconNone", module, WS_NSCRIPTER);
    system_popup = create("system.popup", "SakeIconSys", module, WS_POPUP);
    resource_popup = create("res.popup", "SakeIconRes", module, WS_POPUP);
    plain_popup = create("plain.popup", "SakeIconNone", module, WS_POPUP);
    destroy("plain.popup", plain_popup);
    destroy("res.popup", resource_popup);
    destroy("system.popup", system_popup);
    destroy("plain", plain);
    destroy("system", system);
    destroy("second", second);
    destroy("first", first);
    put("iconerr: end\r\n");
    ExitProcess(42);
}
