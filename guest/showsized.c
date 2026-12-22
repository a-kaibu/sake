/*
 * 大きさを変えて活性になった後の ShowWindow(SW_SHOWDEFAULT) (user32)。体験版 9e38 (BISHOP) の起動と同じ順に、大きさ 0 の
 * 隠れたウィンドウを作り、システムメニューの SC_SIZE と SC_MAXIMIZE を消し、SetWindowPos(SWP_NOZORDER | SWP_FRAMECHANGED) で
 * 大きさを変え (ウィンドウは活性になる)、SW_SHOWDEFAULT で見せて UpdateWindow する。メッセージの書き方は guest/proclog.h。
 */
#include "proclog.h"

IMPORT HINSTANCE WINAPI GetModuleHandleW(LPCWSTR name);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT BOOL WINAPI DeleteMenu(HMENU menu, UINT position, UINT flags);

#define WS_TRIAL 0x02CA0000u
#define CS_CLASSDC 0x0040u
#define SC_SIZE 0xF000u
#define SC_MAXIMIZE 0xF030u
#define SW_SHOWDEFAULT 10
#define BLACK_BRUSH 4

static void step(const char *name) {
    put(name);
    put("\r\n");
    depth++;
    SetLastError(MARK);
}

static void done(const char *name, DWORD value) {
    DWORD error = GetLastError();
    depth--;
    put_value(name, value);
    put_value(" error", error);
    put("\r\n");
}

static void state(HWND window) {
    put_value("focus", GetFocus() == window);
    put_value(" style", (DWORD)GetWindowLongW(window, -16));
    put("\r\n");
}

static HWND run(void) {
    HWND window;
    HMENU menu;
    step("create.call");
    window = CreateWindowExW(0, L"SakeShowSized", L"sized", WS_TRIAL, 0, 0, 0, 0, GetDesktopWindow(), NULL, GetModuleHandleW(NULL), NULL);
    done("window", window != NULL);
    menu = GetSystemMenu(window, FALSE);
    step("delete_size.call");
    done("delete_size", (DWORD)DeleteMenu(menu, SC_SIZE, 0));
    step("delete_maximize.call");
    done("delete_maximize", (DWORD)DeleteMenu(menu, SC_MAXIMIZE, 0));
    step("move.call");
    done("move", (DWORD)SetWindowPos(window, NULL, 100, 50, 646, 509, 0x24));
    state(window);
    step("show.call");
    done("show", (DWORD)ShowWindow(window, SW_SHOWDEFAULT));
    state(window);
    step("update.call");
    done("update", (DWORD)UpdateWindow(window));
    return window;
}

void entry(void) {
    WNDCLASSEXW wc;
    HWND first;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showsized: start\r\n");
    class_icon = LoadIconW(NULL, (LPCWSTR)32512);
    wc.size = sizeof(wc);
    wc.style = CS_CLASSDC;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleW(NULL);
    wc.icon = class_icon;
    wc.cursor = LoadCursorW(NULL, (LPCWSTR)32512);
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = L"SakeShowSized";
    wc.icon_small = NULL;
    put_value("class", RegisterClassExW(&wc) != 0);
    put("\r\n");
    first = run();
    step("destroy.call");
    done("destroy", (DWORD)DestroyWindow(first));
    put("showsized: end\r\n");
    ExitProcess(42);
}
