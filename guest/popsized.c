/*
 * 位置と大きさを渡したポップアップの縦断シナリオ (user32 の CreateWindowExA)。古いゲームは題名の欄・システムメニュー・
 * 最小化と最大化のボタンのあるポップアップ (WS_POPUP | WS_CLIPCHILDREN | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX |
 * WS_MAXIMIZEBOX) を (0, 0) に 800x600 で作る。
 *
 * - <名前>.msg: 作る間に手続きが受けたメッセージの番号の順。
 * - <名前>.window・client: GetWindowRect・GetClientRect の長方形。<名前>.style・ex_style: 様式。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);

#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define CLASS_NAME "SakePopSized"

static const char *label;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    put(label);
    put(".msg=");
    put_hex(msg);
    put("\r\n");
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void rect_line(const char *name, const char *what, const RECT *rect) {
    put(name);
    put(".");
    put(what);
    put("=");
    put_hex((DWORD)rect->left);
    put(",");
    put_hex((DWORD)rect->top);
    put(",");
    put_hex((DWORD)rect->right);
    put(",");
    put_hex((DWORD)rect->bottom);
    put("\r\n");
}

static void create(const char *name, DWORD style, int cx, int cy, HINSTANCE instance) {
    HWND hwnd;
    RECT rect;
    label = name;
    hwnd = CreateWindowExA(0, CLASS_NAME, "pop", style, 0, 0, cx, cy, NULL, NULL, instance, NULL);
    put(name);
    put(".made=");
    put_hex(hwnd != NULL);
    put("\r\n");
    GetWindowRect(hwnd, &rect);
    rect_line(name, "window", &rect);
    GetClientRect(hwnd, &rect);
    rect_line(name, "client", &rect);
    put(name);
    put(".style=");
    put_hex((DWORD)GetWindowLongA(hwnd, GWL_STYLE));
    put(" ex_style=");
    put_hex((DWORD)GetWindowLongA(hwnd, GWL_EXSTYLE));
    put("\r\n");
    label = "destroy";
    DestroyWindow(hwnd);
}

void entry(void) {
    WNDCLASSA wc;
    HINSTANCE instance = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("popsized: start\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    label = "class";
    RegisterClassA(&wc);
    create("maximizable", 0x82CB0000u, 800, 600, instance);
    create("captioned", 0x82CA0000u, 800, 600, instance);
    create("thick", 0x82CE0000u, 640, 480, instance);
    create("plain", WS_POPUP, 640, 480, instance);
    put("popsized: exit\r\n");
    ExitProcess(42);
}
