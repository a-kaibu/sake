/*
 * メニューつきのポップアップの縦断シナリオ (user32 の CreateWindowExA)。古い体験版は題名の欄・システムメニュー・
 * 最小化と最大化のボタンのあるポップアップ (0x82CB0000) を、資源から読んだメニューをつけて (0, 0) に 800x600 で作る。
 * 資源は guest/popmenu.rc。
 *
 * - <名前>.msg: 作る間に手続きが受けたメッセージの番号の順。
 * - <名前>.made・menu: 作れたか、GetMenu が渡したメニューか。window・client: 長方形。style・ex_style: 様式。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HANDLE WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI GetMenu(HWND hwnd);

#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define CLASS_NAME "SakePopMenu"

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
    HANDLE menu = LoadMenuA(instance, "SAKEPOPMENU");
    label = name;
    hwnd = CreateWindowExA(0, CLASS_NAME, "pop", style, 0, 0, cx, cy, NULL, menu, instance, NULL);
    put(name);
    put(".made=");
    put_hex(hwnd != NULL);
    put(" menu=");
    put_hex(GetMenu(hwnd) == menu);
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
    put("popmenu: start\r\n");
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
    create("plain", 0x80000000u, 640, 480, instance);
    put("popmenu: exit\r\n");
    ExitProcess(42);
}
