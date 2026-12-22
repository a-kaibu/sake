/*
 * 子を持つゲストの窓が DefWindowProcA へ渡す、コントロールのメッセージの既定の処理: WM_CTLCOLOR* (点の模様のブラシの
 * WM_CTLCOLORSCROLLBAR を除く) が DC に置く色と返すブラシ (初めの二つのどちらと同じか)、WM_PARENTNOTIFY の答え。最後のエラーも見る。
 */
#include "out.h"
#include "user.h"

IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT BOOL WINAPI DeleteDC(HANDLE dc);
IMPORT DWORD WINAPI GetTextColor(HANDLE dc);
IMPORT DWORD WINAPI GetBkColor(HANDLE dc);
IMPORT DWORD WINAPI SetTextColor(HANDLE dc, DWORD color);
IMPORT DWORD WINAPI SetBkColor(HANDLE dc, DWORD color);
IMPORT int WINAPI GetBkMode(HANDLE dc);

#define MARK 1234u
#define CLASS_NAME "SakeDefCtl"

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    HANDLE dc;
    UINT msg;
    LRESULT result;
    static LRESULT brushes[2];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("defctl: start\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    put_value("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, CLASS_NAME, CLASS_NAME, 0x80000000u, 40, 40, 100, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
    put_value(" window", window != NULL);
    put("\r\n");
    dc = CreateCompatibleDC(NULL);
    for (msg = 0x0132u; msg <= 0x0138u; msg++) {
        if (msg == 0x0137u) {
            continue;
        }
        SetTextColor(dc, 0x00123456u);
        SetBkColor(dc, 0x00654321u);
        SetLastError(MARK);
        result = DefWindowProcA(window, msg, (WPARAM)dc, (LPARAM)window);
        put_value("color", msg);
        put_value(" error", GetLastError());
        put_value(" text", GetTextColor(dc));
        put_value(" back", GetBkColor(dc));
        put_value(" mode", (DWORD)GetBkMode(dc));
        if (msg <= 0x0133u) {
            brushes[msg - 0x0132u] = result;
        }
        put_value(" first", result != 0 && result == brushes[0]);
        put_value(" second", result != 0 && result == brushes[1]);
        put("\r\n");
    }
    DeleteDC(dc);
    for (msg = 0x0001u; msg <= 0x0002u; msg++) {
        SetLastError(MARK);
        result = DefWindowProcA(window, 0x0210u, 100u << 16 | msg, (LPARAM)window);
        put_value("parentnotify", msg);
        put_value(" result", (DWORD)result);
        put_value(" error", GetLastError());
        put("\r\n");
    }
    put_value("destroy", (DWORD)DestroyWindow(window));
    put("\r\ndefctl: exit\r\n");
    ExitProcess(42);
}
