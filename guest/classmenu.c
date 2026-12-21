/*
 * クラスのメニューの縦断シナリオ (user32 の RegisterClassExA・CreateWindowExA)。古い体験版は WNDCLASSEXA の
 * lpszMenuName に資源の番号 (MAKEINTRESOURCE(101)) を書いて登録し、メニューを渡さずにウィンドウを作る。
 * 資源は guest/classmenu.rc。
 *
 * - <名前>.msg: 作る間に手続きが受けたメッセージの番号の順。
 * - register: 登録の答えが 0 でないか。<名前>.made・menu: 作れたか、GetMenu が NULL でないか。window・client: 長方形。style・ex_style: 様式。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT ATOM WINAPI RegisterClassExA(const void *wc);

typedef struct {
    UINT size;
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HINSTANCE instance;
    HANDLE icon;
    HANDLE cursor;
    HANDLE background;
    LPCSTR menu_name;
    LPCSTR class_name;
    HANDLE icon_small;
} CLASS_EX;
IMPORT HANDLE WINAPI GetMenu(HWND hwnd);

#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define CLASS_NAME "SakeClassMenu"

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
    put(" menu=");
    put_hex(GetMenu(hwnd) != NULL);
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
    CLASS_EX wc;
    HINSTANCE instance = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("classmenu: start\r\n");
    wc.size = sizeof wc;
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = (LPCSTR)101;
    wc.class_name = CLASS_NAME;
    wc.icon_small = NULL;
    label = "class";
    put("register=");
    put_hex(RegisterClassExA(&wc) != 0);
    put("\r\n");
    create("overlapped", 0x00CA0000u, 640, 480, instance);
    create("popup", 0x82CA0000u, 640, 480, instance);
    put("classmenu: exit\r\n");
    ExitProcess(42);
}
