/*
 * 題名の欄のあるウィンドウの WM_NCACTIVATE の既定の処理が送るメッセージを確かめる (user32 の DefWindowProcA)。
 * メニューの無い、題名の欄のあるポップアップ (様式 0x82CA0000、0x0 と 200x100) を隠れたまま作り、DefWindowProcA を直に
 * WM_NCACTIVATE (wParam 0 と 1) で呼ぶ。三つ目の 0x0 のウィンドウを ShowWindow(SW_SHOWDEFAULT) で見せて (この間は書かない)
 * から、同じく wParam 1 と 0 で呼ぶ。
 *
 * 既定の処理の中で手続きに届くメッセージを入れ子の深さをつけて書く (WM_GETICON は wParam、他は番号だけ)。他のプロセスが
 * 送る WM_GETOBJECT と、lParam のある WM_GETICON (タスクバーが DPI をつけて送る) は書かない。
 * 呼び出しごとに DefWindowProcA の答えと最後のエラー (前に 1234 にする) を書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);

#define WS_TRIAL 0x82CA0000u
#define MARK 1234u
#define WM_GETOBJECT 0x003Du
#define WM_NCACTIVATE 0x0086u
#define SW_SHOWDEFAULT 10

static int depth;
static int logging;

static void indent(void) {
    int i;
    for (i = 0; i < depth; i++) {
        put("  ");
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (!logging || msg >= 0xC000u || msg == WM_GETOBJECT || (msg == 0x007Fu && lparam != 0)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    indent();
    put("msg=");
    put_hex(msg);
    if (msg == 0x007Fu) {
        put(" wparam=");
        put_hex(wparam);
    }
    put("\r\n");
    depth++;
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    depth--;
    return result;
}

static void call(const char *name, HWND hwnd, WPARAM wparam) {
    LRESULT result;
    put(name);
    put(".call\r\n");
    SetLastError(MARK);
    depth = 1;
    logging = 1;
    result = DefWindowProcA(hwnd, WM_NCACTIVATE, wparam, 0);
    logging = 0;
    depth = 0;
    put(name);
    put("=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    HINSTANCE instance = GetModuleHandleA(NULL);
    HWND empty, sized, shown;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ncactcap: start\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeNcActCap";
    RegisterClassA(&wc);
    empty = CreateWindowExA(0, "SakeNcActCap", "empty", WS_TRIAL, 0, 0, 0, 0, NULL, NULL, instance, NULL);
    sized = CreateWindowExA(0, "SakeNcActCap", "sized", WS_TRIAL, 0, 0, 200, 100, NULL, NULL, instance, NULL);
    call("hidden_empty.off", empty, 0);
    call("hidden_empty.on", empty, 1);
    call("hidden_sized.off", sized, 0);
    call("hidden_sized.on", sized, 1);
    shown = CreateWindowExA(0, "SakeNcActCap", "shown", WS_TRIAL, 0, 0, 0, 0, NULL, NULL, instance, NULL);
    ShowWindow(shown, SW_SHOWDEFAULT);
    call("shown_empty.on", shown, 1);
    call("shown_empty.off", shown, 0);
    DestroyWindow(shown);
    DestroyWindow(empty);
    DestroyWindow(sized);
    put("ncactcap: exit\r\n");
    ExitProcess(42);
}
