/*
 * 見えるウィンドウの WM_SETICON の既定の処理を確かめる (user32 の DefWindowProcA)。
 *
 * 四つのウィンドウを作り、大きいアイコンを三度替える (三度目は二度目と同じ)。ShowWindow で見せてから (この間は書かない)
 * 替え、一つ目は隠れたまま替えるものもある:
 * - 大きさ 0 のポップアップ (様式 0x84CA0000、Delphi の TApplication の形。体験版 c02c)
 * - 大きさのあるポップアップ (様式 0x84CA0000、200x100)
 * - 大きさのある重なるウィンドウ (様式 0x00CA0000、200x100)
 * - 題名の欄の無いポップアップ (様式 0x84000000、200x100)
 *
 * WM_SETICON を送る間に手続きに届くメッセージを、入れ子の深さと wParam・lParam をつけて書く (WM_SETICON は番号だけ)。他の
 * プロセスが送る WM_GETOBJECT と、lParam のある WM_GETICON (タスクバーが DPI をつけて送る) は書かない。送るごとに、答えが
 * 前のアイコンかと最後のエラー (前に 1234 にする)、続けて WM_GETICON の三つの答えを書く。その後の WM_NCACTIVATE の既定の
 * 処理が題名の欄のアイコンを尋ね直すかも、同じように書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);

#define MARK 1234u
#define WM_GETOBJECT 0x003Du
#define WM_GETICON 0x007Fu
#define WM_SETICON 0x0080u
#define WM_NCPAINT 0x0085u
#define WM_NCACTIVATE 0x0086u
#define SW_SHOW 5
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
    if (!logging || msg >= 0xC000u || msg == WM_GETOBJECT || (msg == WM_GETICON && lparam != 0)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    indent();
    put("msg=");
    put_hex(msg);
    if (msg != WM_SETICON) {
        put(" wparam=");
        put_hex(msg == WM_NCPAINT && wparam > 1 ? 2 : wparam);
        put(" lparam=");
        put_hex(lparam);
    }
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    depth++;
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    depth--;
    return result;
}

static void put_icon(LRESULT got, HICON old, HICON icon) {
    put(got == 0 ? "none" : got == (LRESULT)icon ? "new" : got == (LRESULT)old ? "old" : "other");
}

static void set(const char *name, HWND hwnd, HICON old, HICON icon) {
    LRESULT result;
    DWORD error;
    WPARAM kind;
    put(name);
    put(".set\r\n");
    depth = 1;
    logging = 1;
    SetLastError(MARK);
    result = SendMessageA(hwnd, WM_SETICON, 1, (LPARAM)icon);
    error = GetLastError();
    logging = 0;
    depth = 0;
    put(name);
    put("=");
    put_icon(result, old, icon);
    put(" error=");
    put_hex(error);
    put(" get=");
    for (kind = 0; kind < 3; kind++) {
        put(kind ? "," : "");
        put_icon(SendMessageA(hwnd, WM_GETICON, kind, 0), old, icon);
    }
    put("\r\n");
}

static void ask(const char *name, HWND hwnd) {
    DWORD error;
    put(name);
    put(".ask\r\n");
    depth = 1;
    logging = 1;
    SetLastError(MARK);
    DefWindowProcA(hwnd, WM_NCACTIVATE, 1, 0);
    error = GetLastError();
    logging = 0;
    depth = 0;
    put(name);
    put(".asked error=");
    put_hex(error);
    put("\r\n");
}

static void change(const char *name, HWND hwnd) {
    HICON first = LoadIconA(NULL, (LPCSTR)32512);
    HICON second = LoadIconA(NULL, (LPCSTR)32513);
    set(name, hwnd, NULL, first);
    set(name, hwnd, first, second);
    set(name, hwnd, first, second);
}

/* 見せてから替える。`hidden` なら隠れたまま替える。 */
static void run(const char *name, DWORD style, int size, int hidden) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    HWND hwnd = CreateWindowExA(0, "SakeIconVis", "icons", style, 100, 100, size, size, NULL, NULL, instance, NULL);
    if (!hidden) {
        ShowWindow(hwnd, size ? SW_SHOW : SW_SHOWDEFAULT);
    }
    change(name, hwnd);
    if (style & 0x00C00000u) {
        ask(name, hwnd);
    }
    DestroyWindow(hwnd);
}

void entry(void) {
    WNDCLASSA wc;
    HINSTANCE instance = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("iconvis: start\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeIconVis";
    RegisterClassA(&wc);
    run("hidden", 0x84CA0000u, 0, 1);
    run("empty", 0x84CA0000u, 0, 0);
    run("popup", 0x84CA0000u, 200, 0);
    run("framed", 0x00CA0000u, 200, 0);
    run("bare", 0x84000000u, 200, 0);
    put("iconvis: exit\r\n");
    ExitProcess(42);
}
