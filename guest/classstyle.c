/*
 * クラスの様式を後から読み書きする縦断シナリオ (user32 の GetClassLongA・SetClassLongA の GCL_STYLE)。
 * 体験版 0b71 は CS_DBLCLKS のクラスの様式を読み、CS_DBLCLKS を落として書き戻す。
 *
 * 登録した様式ごとに GetClassLongA の答え、SetClassLongA の返す前の様式、書いた後の GetClassLongA と GetClassInfoA の
 * 様式を書き、同じクラスのもう一つのウィンドウからも見えるかを書く。CS_DBLCLKS を落としたクラスのウィンドウへ続けて二度
 * 押しを届けた時の番号 (WM_LBUTTONDBLCLK か WM_LBUTTONDOWN か) は、様式の印だけで決まるので測らない。
 */
#include "out.h"
#include "user.h"

#define MARK 1234u
#define GCL_STYLE (-26)

IMPORT DWORD WINAPI GetClassLongA(HWND hwnd, int index);
IMPORT DWORD WINAPI SetClassLongA(HWND hwnd, int index, LONG value);
IMPORT BOOL WINAPI GetClassInfoA(HINSTANCE instance, LPCSTR name, WNDCLASSA *wc);

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void answer(const char *label, DWORD value) {
    DWORD error = GetLastError();
    put(label);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void set(HWND window, HWND other, LPCSTR name, DWORD style) {
    WNDCLASSA info;
    SetLastError(MARK);
    answer("  set", SetClassLongA(window, GCL_STYLE, (LONG)style));
    SetLastError(MARK);
    answer("  get", GetClassLongA(window, GCL_STYLE));
    line("  other", GetClassLongA(other, GCL_STYLE));
    GetClassInfoA(GetModuleHandleA(NULL), name, &info);
    line("  info", info.style);
}

static void run(LPCSTR name, UINT style) {
    WNDCLASSA wc;
    HWND window;
    HWND other;
    wc.style = style;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = name;
    put(name);
    put("\r\n");
    RegisterClassA(&wc);
    window = CreateWindowExA(0, name, "a", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    other = CreateWindowExA(0, name, "b", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    SetLastError(MARK);
    answer("  get", GetClassLongA(window, GCL_STYLE));
    set(window, other, name, style & ~8u);
    set(window, other, name, 0);
    set(window, other, name, 8);
    set(window, other, name, 3);
    set(window, other, name, 11);
    DestroyWindow(other);
    DestroyWindow(window);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    run("SakeStyleDouble", 8);
    run("SakeStyleRedraw", 11);
    run("SakeStyleNone", 0);
    ExitProcess(42);
}
