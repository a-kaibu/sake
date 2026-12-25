/* user32 の W の関数を使うゲストの宣言。A の宣言は guest/user.h。SDK のヘッダには依存しない。 */
#ifndef SAKE_GUEST_USERW_H
#define SAKE_GUEST_USERW_H

#include "user.h"

typedef unsigned short WCHAR;
typedef const WCHAR *LPCWSTR;

typedef struct {
    UINT size;
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HINSTANCE instance;
    HICON icon;
    HCURSOR cursor;
    HBRUSH background;
    LPCWSTR menu_name;
    LPCWSTR class_name;
    HICON icon_small;
} WNDCLASSEXW;

typedef struct {
    LPVOID create_params;
    HINSTANCE instance;
    HMENU menu;
    HWND parent;
    int cy;
    int cx;
    int y;
    int x;
    LONG style;
    LPCWSTR name;
    LPCWSTR class_name;
    DWORD ex_style;
} CREATESTRUCTW;

typedef struct {
    HWND hwnd;
    HWND after;
    int x;
    int y;
    int cx;
    int cy;
    UINT flags;
} WINDOWPOS;

IMPORT ATOM WINAPI RegisterClassExW(const WNDCLASSEXW *wc);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex_style, LPCWSTR class_name, LPCWSTR name, DWORD style, int x, int y, int cx,
                                   int cy, HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);
IMPORT LRESULT WINAPI DefWindowProcW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HICON WINAPI LoadIconW(HINSTANCE instance, LPCWSTR name);
IMPORT HCURSOR WINAPI LoadCursorW(HINSTANCE instance, LPCWSTR name);
IMPORT LONG WINAPI SetWindowLongW(HWND hwnd, int index, LONG value);
IMPORT LONG WINAPI GetWindowLongW(HWND hwnd, int index);
IMPORT BOOL WINAPI SetWindowTextW(HWND hwnd, LPCWSTR text);
IMPORT int WINAPI GetWindowTextW(HWND hwnd, WCHAR *text, int max);
IMPORT int WINAPI GetClassNameW(HWND hwnd, WCHAR *name, int max);
IMPORT BOOL WINAPI IsWindowUnicode(HWND hwnd);

#endif
