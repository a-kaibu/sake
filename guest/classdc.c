/*
 * CS_CLASSDC の縦断シナリオ (user32 の GetDC・ReleaseDC・BeginPaint・WindowFromDC)。体験版 9e38 は CS_CLASSDC (0x40) の
 * クラスのウィンドウの GetDC を一度だけ呼んで使い続ける。
 *
 * 同じクラスの隠れたポップアップ二つと、CS_CLASSDC の無いクラスの一つで、GetDC の返す DC がウィンドウの間・ReleaseDC の
 * 後・壊した後に同じか、選んだもの (文字の色) が残るか、DC の描く先のウィンドウと描ける範囲を書く。DC の数値は書かない。
 */
#include "proclog.h"

IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);
IMPORT HWND WINAPI WindowFromDC(HANDLE dc);
IMPORT DWORD WINAPI SetTextColor(HANDLE dc, DWORD color);
IMPORT DWORD WINAPI GetTextColor(HANDLE dc);
IMPORT int WINAPI GetClipBox(HANDLE dc, RECT *rect);

static HWND windows[2];

static LRESULT CALLBACK quiet(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcW(hwnd, msg, wparam, lparam);
}

static void dc_state(const char *name, HANDLE dc, HANDLE first) {
    RECT box = {-1, -1, -1, -1};
    HWND owner = WindowFromDC(dc);
    put(name);
    put_value(" dc", dc != NULL);
    put_value(" first", dc == first);
    put_value(" owner", owner == NULL ? 0u : (owner == windows[0] ? 1u : (owner == windows[1] ? 2u : 3u)));
    put_value(" color", GetTextColor(dc));
    put_value(" clip", (DWORD)GetClipBox(dc, &box));
    put_rect(" box", &box);
    put("\r\n");
}

static void released(const char *name, HWND window, HANDLE dc) {
    int result;
    SetLastError(MARK);
    result = ReleaseDC(window, dc);
    put_value(name, (DWORD)result);
    put_value(" error", GetLastError());
    put("\r\n");
}

void entry(void) {
    WNDCLASSEXW wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HANDLE first;
    HANDLE second;
    HANDLE got;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("classdc: start\r\n");
    wc.size = sizeof(wc);
    wc.style = 0x0040u;
    wc.proc = quiet;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = L"SakeClassDc";
    wc.icon_small = NULL;
    put_value("class", RegisterClassExW(&wc) != 0);
    put("\r\n");
    for (i = 0; i < 2; i++) {
        windows[i] = CreateWindowExW(0, L"SakeClassDc", L"dc", WS_POPUP, 10 + i, 20, 30 + i, 40, NULL, NULL, module, NULL);
        put_value("window", windows[i] != NULL);
        put("\r\n");
    }
    first = GetDC(windows[0]);
    dc_state("get0", first, first);
    put_value("set_color", SetTextColor(first, 0x00112233u));
    put("\r\n");
    dc_state("get0_again", GetDC(windows[0]), first);
    second = GetDC(windows[1]);
    dc_state("get1", second, first);
    dc_state("first_after_get1", first, first);
    released("release0", windows[0], first);
    dc_state("released0", first, first);
    got = GetDC(windows[0]);
    dc_state("get0_released", got, first);
    released("release1", windows[1], second);
    got = GetDC(windows[1]);
    dc_state("get1_released", got, first);
    put_value("destroy0", (DWORD)DestroyWindow(windows[0]));
    put("\r\n");
    got = GetDC(windows[1]);
    dc_state("get1_destroyed0", got, first);
    put_value("destroy1", (DWORD)DestroyWindow(windows[1]));
    put("\r\n");
    windows[0] = CreateWindowExW(0, L"SakeClassDc", L"dc", WS_POPUP, 10, 20, 30, 40, NULL, NULL, module, NULL);
    got = GetDC(windows[0]);
    dc_state("get_new", got, first);
    put("classdc: end\r\n");
    ExitProcess(42);
}
