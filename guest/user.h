/* window のゲストが使う user32 と kernel32 の追加の宣言。SDK のヘッダには依存しない。 */
#ifndef SAKE_GUEST_USER_H
#define SAKE_GUEST_USER_H

#include "win.h"

typedef void *HWND;
typedef void *HINSTANCE;
typedef void *HMENU;
typedef void *HICON;
typedef void *HCURSOR;
typedef void *HBRUSH;
typedef unsigned int UINT;
#ifdef _WIN64
typedef __SIZE_TYPE__ WPARAM;
typedef __PTRDIFF_TYPE__ LPARAM;
typedef __PTRDIFF_TYPE__ LRESULT;
typedef __SIZE_TYPE__ UINT_PTR;
#else
typedef unsigned int WPARAM;
typedef long LPARAM;
typedef long LRESULT;
typedef unsigned int UINT_PTR;
#endif
typedef unsigned short ATOM;

#define CALLBACK __stdcall

typedef LRESULT(CALLBACK *WNDPROC)(HWND, UINT, WPARAM, LPARAM);
typedef void(CALLBACK *TIMERPROC)(HWND, UINT, UINT_PTR, DWORD);

typedef struct {
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HINSTANCE instance;
    HICON icon;
    HCURSOR cursor;
    HBRUSH background;
    LPCSTR menu_name;
    LPCSTR class_name;
} WNDCLASSA;

typedef struct {
    LONG x;
    LONG y;
} POINT;

typedef struct {
    LONG left;
    LONG top;
    LONG right;
    LONG bottom;
} RECT;

typedef struct {
    HWND hwnd;
    UINT message;
    WPARAM wparam;
    LPARAM lparam;
    DWORD time;
    POINT pt;
} MSG;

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
    LPCSTR name;
    LPCSTR class_name;
    DWORD ex_style;
} CREATESTRUCTA;

#define WS_POPUP 0x80000000u
#define WM_CREATE 0x0001u
#define WM_DESTROY 0x0002u
#define WM_MOVE 0x0003u
#define WM_SIZE 0x0005u
#define WM_CLOSE 0x0010u
#define WM_QUIT 0x0012u
#define WM_NCCREATE 0x0081u
#define WM_NCDESTROY 0x0082u
#define WM_NCCALCSIZE 0x0083u
#define WM_TIMER 0x0113u
#define WM_APP 0x8000u
#define PM_NOREMOVE 0x0000u
#define PM_REMOVE 0x0001u
#define GWL_USERDATA (-21)

IMPORT HINSTANCE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT ATOM WINAPI RegisterClassA(const WNDCLASSA *wc);
IMPORT BOOL WINAPI UnregisterClassA(LPCSTR name, HINSTANCE instance);
IMPORT HWND WINAPI CreateWindowExA(DWORD ex_style, LPCSTR class_name, LPCSTR name, DWORD style, int x, int y, int cx,
                                   int cy, HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI IsWindow(HWND hwnd);
IMPORT LRESULT WINAPI DefWindowProcA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI PostMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI PeekMessageA(MSG *msg, HWND hwnd, UINT first, UINT last, UINT remove);
IMPORT BOOL WINAPI GetMessageA(MSG *msg, HWND hwnd, UINT first, UINT last);
IMPORT LRESULT WINAPI DispatchMessageA(const MSG *msg);
IMPORT void WINAPI PostQuitMessage(int code);
IMPORT UINT_PTR WINAPI SetTimer(HWND hwnd, UINT_PTR id, UINT elapse, TIMERPROC proc);
IMPORT BOOL WINAPI KillTimer(HWND hwnd, UINT_PTR id);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
IMPORT LONG WINAPI SetWindowLongA(HWND hwnd, int index, LONG value);

#endif
