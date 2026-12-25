/*
 * 題名の欄のアイコンを WM_SETICON で替えた隠れたウィンドウが、WM_GETICON に何を答えるかの縦断シナリオ。体験版 206195984562
 * (WinRAR の自己解凍書庫) は、ダイアログに ICON_BIG だけを替えてから活性にするので、既定の処理が ICON_SMALL2 を尋ねる。
 *
 * - システムメニューのあるポップアップ、無いポップアップ、重なるウィンドウ、クラスにアイコンのあるポップアップで、大きい・小さいアイコンを替え、
 *   同じものへ替え、NULL に戻す。答えのハンドルは値ではなく、替えたアイコンのどれか、0 か、他 (Windows が作ったもの) かと、
 *   直前の ICON_SMALL2 の答えと同じかを書く。
 * - 同じ大きいアイコンに替えた二つのウィンドウの、作られた小さいアイコンが同じハンドルか。
 * - 題名の欄だけのポップアップの枠の計り直し・移動・様式の変更が WM_GETICON を送るか。
 *
 * どのウィンドウも見せない。
 */
#include "winlog.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);

#define WM_SETICON 0x0080u
#define ICON_SMALL 0u
#define ICON_BIG 1u
#define ICON_SMALL2 2u

static HICON application;
static HICON warning;
static HICON resource;
static HICON made;

static void put_icon(const char *name, HICON icon) {
    put(name);
    put("=");
    put(icon == NULL ? "0" : icon == application ? "application" : icon == warning ? "warning" : icon == resource ? "resource" : "other");
}

static void ask(HWND hwnd, WPARAM kind) {
    HICON icon;
    put_value("  get", kind);
    SetLastError(MARK);
    icon = (HICON)SendMessageA(hwnd, WM_GETICON, kind, 0);
    {
        DWORD error = GetLastError();
        put_icon(" icon", icon);
        if (kind == ICON_SMALL2) {
            put_value(" same_as_last", icon == made);
            made = icon;
        }
        put_value(" error", error);
    }
    put("\r\n");
}

static void ask_all(HWND hwnd) {
    ask(hwnd, ICON_SMALL2);
    ask(hwnd, ICON_SMALL2);
    ask(hwnd, ICON_SMALL);
    ask(hwnd, ICON_BIG);
}

static void set(const char *name, HWND hwnd, WPARAM kind, HICON icon) {
    HICON old;
    DWORD error;
    put(name);
    put("\r\n");
    logging = 1;
    SetLastError(MARK);
    old = (HICON)SendMessageA(hwnd, WM_SETICON, kind, (LPARAM)icon);
    error = GetLastError();
    logging = 0;
    put_icon("  old", old);
    put_value(" error", error);
    put("\r\n");
    ask_all(hwnd);
}

static LRESULT WINAPI icon_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    /* 替えるアイコンのハンドルの値は実行のたびに変わる。 */
    if (msg == WM_SETICON || msg == WM_WINDOWPOSCHANGED) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    return naming_proc(hwnd, msg, wparam, lparam);
}

static void register_class(HINSTANCE module, const char *name, HICON icon) {
    WNDCLASSA wc;
    wc.style = 0;
    wc.proc = icon_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = icon;
    wc.cursor = NULL;
    wc.background = (HBRUSH)6;
    wc.menu_name = NULL;
    wc.class_name = name;
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
}

static void icons(const char *name, const char *class_name, DWORD style, HINSTANCE module) {
    HWND hwnd = CreateWindowExA(0, class_name, name, style, 100, 60, 300, 200, NULL, NULL, module, NULL);
    put(name);
    put("\r\n");
    watch(0, hwnd, "window");
    made = NULL;
    ask_all(hwnd);
    set("big.resource", hwnd, ICON_BIG, resource);
    set("big.resource.again", hwnd, ICON_BIG, resource);
    set("big.application", hwnd, ICON_BIG, application);
    set("small.warning", hwnd, ICON_SMALL, warning);
    set("big.resource.with_small", hwnd, ICON_BIG, resource);
    set("small.null", hwnd, ICON_SMALL, NULL);
    set("small.null.twice", hwnd, ICON_SMALL, NULL);
    set("big.null", hwnd, ICON_BIG, NULL);
    set("big.null.again", hwnd, ICON_BIG, NULL);
    set("small.null.again", hwnd, ICON_SMALL, NULL);
    set("small.first", hwnd, ICON_SMALL, resource);
    set("big.after_small", hwnd, ICON_BIG, warning);
    set("small.other", hwnd, ICON_SMALL, application);
    set("small.null.system", hwnd, ICON_SMALL, NULL);
    set("big.resource.last", hwnd, ICON_BIG, resource);
    put_value("destroy", (DWORD)DestroyWindow(hwnd));
    put("\r\n");
}

/* 同じ大きいアイコンに替えた二つのウィンドウの ICON_SMALL2 が同じハンドルか。 */
static void pair(HINSTANCE module) {
    HWND first = CreateWindowExA(0, "SakeBigIcon", "first", 0x80C80000u, 100, 60, 300, 200, NULL, NULL, module, NULL);
    HWND second = CreateWindowExA(0, "SakeBigIcon", "second", 0x80C80000u, 100, 60, 300, 200, NULL, NULL, module, NULL);
    SendMessageA(first, WM_SETICON, ICON_BIG, (LPARAM)resource);
    SendMessageA(second, WM_SETICON, ICON_BIG, (LPARAM)resource);
    put_value("pair.same", SendMessageA(first, WM_GETICON, ICON_SMALL2, 0) == SendMessageA(second, WM_GETICON, ICON_SMALL2, 0));
    put("\r\n");
    DestroyWindow(second);
    DestroyWindow(first);
}

/* 題名の欄だけのポップアップで、枠に触る呼び出しが送るもの。 */
static HWND caption_only(HINSTANCE module, const char *name) {
    HWND hwnd = CreateWindowExA(0, "SakeBigIcon", name, 0x80C00000u, 100, 60, 300, 200, NULL, NULL, module, NULL);
    watch(0, hwnd, "window");
    put(name);
    put("\r\n");
    return hwnd;
}

static void framed(HINSTANCE module) {
    HWND hwnd = caption_only(module, "framed");
    logging = 1;
    call_begin("activate");
    call_end("activate", (DWORD)SendMessageA(hwnd, WM_NCACTIVATE, 1, 0));
    call_begin("frame");
    call_end("frame", (DWORD)SetWindowPos(hwnd, NULL, 0, 0, 0, 0, 0x37u));
    call_begin("move");
    call_end("move", (DWORD)MoveWindow(hwnd, 120, 80, 320, 220, 0));
    call_begin("exstyle");
    call_end("exstyle", (DWORD)SetWindowLongA(hwnd, GWL_EXSTYLE, 0x10));
    logging = 0;
    DestroyWindow(hwnd);
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("bigicon: start\r\n");
    application = LoadIconA(NULL, (LPCSTR)32512);
    warning = LoadIconA(NULL, (LPCSTR)32515);
    resource = LoadIconA(module, (LPCSTR)100);
    put_value("loaded", application != NULL && warning != NULL && resource != NULL);
    put("\r\n");
    register_class(module, "SakeBigIcon", NULL);
    register_class(module, "SakeBigIconClass", application);
    icons("popup", "SakeBigIcon", 0x80C80000u, module);
    icons("caption", "SakeBigIcon", 0x80C00000u, module);
    icons("overlapped", "SakeBigIcon", 0x00CA0000u, module);
    icons("class", "SakeBigIconClass", 0x80C80000u, module);
    pair(module);
    framed(module);
    put("bigicon: end\r\n");
    ExitProcess(42);
}
