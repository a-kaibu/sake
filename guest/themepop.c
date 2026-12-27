/*
 * 子でないウィンドウの SetWindowTheme (Notepad++ がツールチップに呼ぶ) と、持ち主の作成の中で作る持ち主のあるウィンドウを問うゲスト。
 *
 * 各呼び出しは、呼び出しの中でウィンドウの手続きに届いたメッセージの番号、答え、最後のエラーを書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "answer.h"

typedef unsigned short WCHAR;
typedef void *HWND;
typedef __SIZE_TYPE__ WPARAM;
typedef __PTRDIFF_TYPE__ LPARAM, LRESULT;

typedef struct {
    unsigned int style;
    void *proc;
    int class_extra, window_extra;
    void *instance, *icon, *cursor, *background;
    const WCHAR *menu_name, *class_name;
} WNDCLASSW;

IMPORT LRESULT WINAPI DefWindowProcW(HWND window, unsigned int message, WPARAM wparam, LPARAM lparam);
IMPORT unsigned short WINAPI RegisterClassW(const WNDCLASSW *wanted);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex, const WCHAR *cls, const WCHAR *title, DWORD style, int x, int y, int w, int h, HWND parent, void *menu, void *instance, void *param);
IMPORT long WINAPI SetWindowTheme(HWND window, const WCHAR *app, const WCHAR *ids);
IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT HWND WINAPI GetWindow(HWND hwnd, unsigned int command);

static const WCHAR CLASS[] = {'s', 'a', 'k', 'e', 'P', 'o', 'p', 0};
static const WCHAR NESTED[] = {'s', 'a', 'k', 'e', 'N', 'e', 's', 't', 0};
static const WCHAR TIPS[] = {'t', 'o', 'o', 'l', 't', 'i', 'p', 's', '_', 'c', 'l', 'a', 's', 's', '3', '2', 0};
static const WCHAR OTHER[] = {'D', 'a', 'r', 'k', 'M', 'o', 'd', 'e', '_', 'E', 'x', 'p', 'l', 'o', 'r', 'e', 'r', 0};
static const WCHAR EMPTY[] = {0};

static int listening;

static LRESULT WINAPI proc(HWND window, unsigned int message, WPARAM wparam, LPARAM lparam) {
    if (listening) {
        line("  message", message);
    }
    return DefWindowProcW(window, message, wparam, lparam);
}

/* 作成の中で、持ち主のあるポップアップと tooltips_class32 を作る。 */
static LRESULT WINAPI nesting(HWND window, unsigned int message, WPARAM wparam, LPARAM lparam) {
    if (message == 1) {
        HWND popup, tip;
        put("# in WM_CREATE\r\n");
        listening = 1;
        popup = CreateWindowExW(0, CLASS, EMPTY, 0x80000000u, 0, 0, 10, 10, window, NULL, NULL, NULL);
        line("popup", popup != NULL);
        line("popup.owned", GetWindow(popup, 4) == window);
        tip = CreateWindowExW(0, TIPS, NULL, 3, 0, 0, 0, 0, window, NULL, NULL, NULL);
        line("tip", tip != NULL);
        line("tip.owned", GetWindow(tip, 4) == window);
        listening = 0;
    }
    return proc(window, message, wparam, lparam);
}

static void set(const char *name, HWND window, const WCHAR *app) {
    put("# ");
    put(name);
    put("\r\n");
    listening = 1;
    ANSWER("set", SetWindowTheme(window, app, NULL));
    listening = 0;
}

void entry(void) {
    static const DWORD INIT[2] = {8, 0x8};
    WNDCLASSW wanted = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    HWND popup, owned, overlapped, tip;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("init", (DWORD)InitCommonControlsEx(INIT));
    wanted.proc = (void *)proc;
    wanted.class_name = CLASS;
    RegisterClassW(&wanted);
    wanted.proc = (void *)nesting;
    wanted.class_name = NESTED;
    RegisterClassW(&wanted);
    popup = CreateWindowExW(0, CLASS, EMPTY, 0x80000000u, 0, 0, 100, 100, NULL, NULL, NULL, NULL);
    owned = CreateWindowExW(0, CLASS, EMPTY, 0x80000000u, 0, 0, 100, 100, popup, NULL, NULL, NULL);
    overlapped = CreateWindowExW(0, CLASS, EMPTY, 0x00CF0000u, 0, 0, 100, 100, NULL, NULL, NULL, NULL);
    set("popup.named", popup, OTHER);
    set("popup.null", popup, NULL);
    set("owned.named", owned, OTHER);
    set("overlapped.named", overlapped, OTHER);
    tip = CreateWindowExW(0, TIPS, NULL, 3, 0, 0, 0, 0, popup, NULL, NULL, NULL);
    set("tooltip.named", tip, OTHER);
    line("nested", CreateWindowExW(0, NESTED, EMPTY, 0x80000000u, 0, 0, 100, 100, NULL, NULL, NULL, NULL) != NULL);
    ExitProcess(42);
}
