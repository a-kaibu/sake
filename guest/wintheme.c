/*
 * 子のウィンドウの視覚スタイルの指定 (uxtheme の SetWindowTheme、Notepad++)。
 *
 * 各呼び出しは、呼び出しの中でウィンドウの手続きに届いたメッセージ (番号、wParam と lParam の下と上の 32 ビット)、答え、
 * 最後のエラーを書き、指定の後に "Button" のテーマが開けるかとウィンドウのプロパティを見る。
 */
#include "answer.h"

typedef unsigned short WCHAR;
typedef void *HWND;
typedef void *HTHEME;

#ifdef _WIN64
typedef unsigned long long WPARAM;
typedef long long LPARAM, LRESULT;
#else
typedef unsigned long WPARAM;
typedef long LPARAM, LRESULT;
#endif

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
IMPORT BOOL WINAPI DestroyWindow(HWND window);
IMPORT long WINAPI SetWindowTheme(HWND window, const WCHAR *app, const WCHAR *ids);
IMPORT HTHEME WINAPI OpenThemeData(HWND window, const WCHAR *classes);
IMPORT long WINAPI CloseThemeData(HTHEME theme);
#ifndef _WIN64
typedef BOOL(WINAPI *PROPENUMPROCW)(HWND, const WCHAR *, void *);
IMPORT int WINAPI EnumPropsW(HWND window, PROPENUMPROCW proc);
IMPORT BOOL WINAPI SetPropW(HWND window, const WCHAR *name, void *data);
IMPORT void *WINAPI RemovePropW(HWND window, const WCHAR *name);
IMPORT unsigned short WINAPI GlobalAddAtomW(const WCHAR *name);
IMPORT unsigned short WINAPI GlobalFindAtomW(const WCHAR *name);
static const WCHAR BY_ATOM[] = L"SakeThemeProp";

/* 名前の付いたプロパティは名前、整数のアトムのプロパティは '#'。データは 0 かどうか。 */
static BOOL WINAPI each(HWND window, const WCHAR *name, void *data) {
    char text[64];
    int i = 0;
    (void)window;
    if (((DWORD)name >> 16) == 0) {
        text[i++] = '#';
    } else {
        while (i < 62 && name[i] != 0) {
            text[i] = (char)name[i];
            i++;
        }
    }
    text[i] = 0;
    put("  prop ");
    put(text);
    line(" data", data != NULL);
    return TRUE;
}
#endif

static const WCHAR CLASS[] = {'s', 'a', 'k', 'e', 'T', 'h', 'e', 'm', 'e', 0};
static const WCHAR EMPTY[] = {0};
static const WCHAR OTHER[] = {'D', 'a', 'r', 'k', 'M', 'o', 'd', 'e', '_', 'E', 'x', 'p', 'l', 'o', 'r', 'e', 'r', 0};
static const WCHAR EXPLORER[] = {'E', 'x', 'p', 'l', 'o', 'r', 'e', 'r', 0};
static const WCHAR BUTTON[] = {'B', 'u', 't', 't', 'o', 'n', 0};

static int listening;

static LRESULT WINAPI proc(HWND window, unsigned int message, WPARAM wparam, LPARAM lparam) {
    if (listening) {
        line("  message", message);
        line("  wparam", (DWORD)wparam);
        line("  wparam.high", (DWORD)((unsigned long long)wparam >> 32));
        line("  lparam", (DWORD)lparam);
        line("  lparam.high", (DWORD)((unsigned long long)(WPARAM)lparam >> 32));
    }
    return DefWindowProcW(window, message, wparam, lparam);
}

static void themed(HWND window) {
    HTHEME theme;
    SetLastError(MARK);
    theme = OpenThemeData(window, BUTTON);
    line("  open", theme != NULL);
    line("  open.error", GetLastError());
    if (theme != NULL) CloseThemeData(theme);
}

static void set(const char *name, HWND window, const WCHAR *app, const WCHAR *ids) {
    put("# ");
    put(name);
    put("\r\n");
    listening = 1;
    ANSWER("set", SetWindowTheme(window, app, ids));
    listening = 0;
}

static void shown(const char *name, HWND window, const WCHAR *app) {
    set(name, window, app, NULL);
    themed(window);
}

/* "Button" のテーマを開いたことの無いウィンドウで、指定の置くプロパティだけを見る。 */
static void listed(const char *name, HWND window, const WCHAR *app) {
    set(name, window, app, NULL);
#ifndef _WIN64
    EnumPropsW(window, each);
#endif
}

static HWND child_of(HWND parent) {
    return CreateWindowExW(0, CLASS, EMPTY, 0x40000000u, 0, 0, 10, 10, parent, NULL, NULL, NULL);
}

void entry(void) {
    WNDCLASSW wanted = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    HWND window, first, second;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wanted.proc = (void *)proc;
    wanted.class_name = CLASS;
    RegisterClassW(&wanted);
    window = CreateWindowExW(0, CLASS, EMPTY, 0x00CF0000u, 0, 0, 100, 100, NULL, NULL, NULL, NULL);
    first = child_of(window);
    second = child_of(window);
    put("# before\r\n");
    themed(first);
    shown("null", first, NULL);
    shown("explorer", first, EXPLORER);
    shown("explorer.again", first, EXPLORER);
    shown("other", first, OTHER);
    shown("null.after", first, NULL);
#ifndef _WIN64
    /* 文字列のアトムをアトムの形で付けたプロパティは、列挙に番号と名前のどちらで現れるか。 */
    put("# props.by_atom\r\n");
    SetPropW(second, (const WCHAR *)(DWORD)GlobalAddAtomW(BY_ATOM), (void *)1);
    EnumPropsW(second, each);
    RemovePropW(second, (const WCHAR *)(DWORD)GlobalFindAtomW(BY_ATOM));
#endif
    listed("props.null", second, NULL);
    listed("props.explorer", second, EXPLORER);
    listed("props.explorer.again", second, EXPLORER);
    listed("props.other", second, OTHER);
    listed("props.null.after", second, NULL);
    set("none", NULL, EXPLORER, NULL);
    DestroyWindow(second);
    set("destroyed", second, EXPLORER, NULL);
    DestroyWindow(window);
    ExitProcess(42);
}
