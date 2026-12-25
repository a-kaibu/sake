/*
 * ウィンドウの作成で最初に届く二つのメッセージに入る最後のエラーが、クラスと様式のどれで決まるかを測る縦断シナリオ。
 *
 * 題名の欄のあるポップアップを、何も足さない形、CS_OWNDC、資源のアイコン、WS_EX_APPWINDOW、カーソル、全部の順に、同じクラスで
 * 二回ずつ作って壊す。前の一回目と後の二回目の差で、クラスごとに一度だけの変化も分かる。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "proclog.h"

IMPORT HINSTANCE WINAPI GetModuleHandleW(LPCWSTR name);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);

#define STYLE 0x80CA0000u
#define OWN_DC 0x20u
#define APP_WINDOW 0x00040000u

static LRESULT CALLBACK error_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD error = GetLastError();
    if (msg == 0x0081u || msg == 0x0083u || msg == 0x0001u) {
        put_value(" msg", msg);
        put_value(" error", error);
    }
    SetLastError(MARK);
    return DefWindowProcW(hwnd, msg, wparam, lparam);
}

static void variant(const char *name, LPCWSTR class_name, UINT style, HICON icon, HCURSOR cursor, DWORD ex_style) {
    WNDCLASSEXW wc;
    int round;
    wc.size = sizeof(wc);
    wc.style = style;
    wc.proc = error_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleW(NULL);
    wc.icon = icon;
    wc.cursor = cursor;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = class_name;
    wc.icon_small = NULL;
    RegisterClassExW(&wc);
    for (round = 0; round < 2; round++) {
        HWND window;
        put(name);
        SetLastError(MARK);
        window = CreateWindowExW(ex_style, class_name, L"error", STYLE, 0x68, 0x35, 0x330, 0x27F, NULL, NULL, GetModuleHandleW(NULL), NULL);
        put_value(" created", window != NULL);
        put_value(" error", GetLastError());
        put("\r\n");
        DestroyWindow(window);
    }
}

void entry(void) {
    RECT rect = {0, 0, 800, 600};
    HICON icon;
    HCURSOR cursor;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ownerr: start\r\n");
    icon = LoadIconA(GetModuleHandleW(NULL), (LPCSTR)101);
    cursor = LoadCursorA(NULL, (LPCSTR)32512);
    AdjustWindowRectEx(&rect, STYLE, FALSE, APP_WINDOW);
    variant("plain", L"SakePlain", 0, NULL, NULL, 0);
    variant("owndc", L"SakeOwnDc", OWN_DC, NULL, NULL, 0);
    variant("icon", L"SakeIcon", 0, icon, NULL, 0);
    variant("appwindow", L"SakeAppWindow", 0, NULL, NULL, APP_WINDOW);
    variant("cursor", L"SakeCursor", 0, NULL, cursor, 0);
    variant("all", L"SakeAll", OWN_DC | 8u, icon, cursor, APP_WINDOW);
    put("ownerr: end\r\n");
    ExitProcess(42);
}
