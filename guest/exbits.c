/*
 * 枠の大きさを変えない拡張の様式 (WS_EX_ACCEPTFILES・WS_EX_CONTROLPARENT・WS_EX_APPWINDOW) の縦断シナリオ (user32 の
 * AdjustWindowRectEx・CreateWindowExA)。体験版 0b71 は 0x50010 (三つ全て) で AdjustWindowRectEx を呼んでウィンドウを作る。
 *
 * - adjust.<様式>: 拡張の様式 0 と同じ長方形になるか (same)、答え、後の最後のエラー (前に 1234 にする)。
 * - <名前>.msg: 作る間に手続きが受けたメッセージの番号の順。
 * - <名前>.made・ex_style・style: 作れたか、GetWindowLongA の拡張の様式と様式。
 * - <名前>.same_window・same_client: 拡張の様式 0 で作ったウィンドウと長方形が同じか。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);

#define STYLE 0x00CA0000u
#define MARK 1234u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)

static const char *label;
static RECT plain_window;
static RECT plain_client;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static int same(const RECT *a, const RECT *b) {
    return a->left == b->left && a->top == b->top && a->right == b->right && a->bottom == b->bottom;
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (label) {
        put(label);
        put_value(".msg", msg);
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void adjust(const char *name, DWORD ex_style) {
    RECT plain = {0, 0, 640, 480};
    RECT rect = {0, 0, 640, 480};
    DWORD result;
    AdjustWindowRectEx(&plain, STYLE, FALSE, 0);
    SetLastError(MARK);
    result = (DWORD)AdjustWindowRectEx(&rect, STYLE, FALSE, ex_style);
    put("adjust.");
    put(name);
    put_value(" same", same(&plain, &rect));
    put_value(" result", result);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void create(const char *name, DWORD ex_style, HINSTANCE instance) {
    HWND hwnd;
    RECT window;
    RECT client;
    label = name;
    hwnd = CreateWindowExA(ex_style, "SakeExBits", "exbits", STYLE, 0, 0, 640, 480, NULL, NULL, instance, NULL);
    put(name);
    put_value(".made", hwnd != NULL);
    put_value(" ex_style", (DWORD)GetWindowLongA(hwnd, GWL_EXSTYLE));
    put_value(" style", (DWORD)GetWindowLongA(hwnd, GWL_STYLE));
    put("\r\n");
    GetWindowRect(hwnd, &window);
    GetClientRect(hwnd, &client);
    put(name);
    put_value(".same_window", same(&window, &plain_window));
    put_value(" same_client", same(&client, &plain_client));
    put("\r\n");
    label = "destroy";
    DestroyWindow(hwnd);
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND hwnd;
    RECT first = {0, 0, 640, 480};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("exbits: start\r\n");
    AdjustWindowRectEx(&first, STYLE, FALSE, 0);
    adjust("acceptfiles", 0x00000010u);
    adjust("controlparent", 0x00010000u);
    adjust("appwindow", 0x00040000u);
    adjust("all", 0x00050010u);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeExBits";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    label = NULL;
    hwnd = CreateWindowExA(0, "SakeExBits", "exbits", STYLE, 0, 0, 640, 480, NULL, NULL, instance, NULL);
    GetWindowRect(hwnd, &plain_window);
    GetClientRect(hwnd, &plain_client);
    DestroyWindow(hwnd);
    create("all", 0x00050010u, instance);
    put("exbits: end\r\n");
    ExitProcess(42);
}
