/* Unity 5.6 のプレイヤーのウィンドウ (体験版 35b2 の VBB.exe) のクラスと手続きと、置いた後の状態の書き方。 */
#ifndef SAKE_GUEST_UNITY_H
#define SAKE_GUEST_UNITY_H

#include "winlog.h"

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

IMPORT ATOM WINAPI RegisterClassExW(const WNDCLASSEXW *wc);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex_style, LPCWSTR class_name, LPCWSTR name, DWORD style, int x, int y, int cx, int cy,
                                   HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);
IMPORT LRESULT WINAPI DefWindowProcW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI ValidateRect(HWND hwnd, const RECT *rect);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT UINT WINAPI SendInput(UINT count, const void *inputs, int size);
IMPORT BOOL WINAPI IsIconic(HWND hwnd);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);

#define STYLE 0x00CA0000u
#define SWP_SLIDE 0x001Du
#define SWP_REVEAL 0x0150u
#define HWND_TOPLESS ((HWND)-2)
#define GWL_USERDATA (-21)
#define SW_SHOWDEFAULT 10

static LRESULT CALLBACK unity_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result = 0;
    int quiet;
    name_first(hwnd);
    quiet = unlogged(msg, lparam);
    if (!quiet) {
        enter(hwnd, msg, wparam, lparam);
    }
    switch (msg) {
    case WM_WINDOWPOSCHANGING:
        break;
    case WM_ERASEBKGND:
        result = 1;
        break;
    case WM_PAINT:
        ValidateRect(hwnd, NULL);
        break;
    default:
        result = DefWindowProcW(hwnd, msg, wparam, lparam);
        break;
    }
    if (!quiet) {
        leave(hwnd, msg, lparam, result);
    }
    return result;
}

static inline void state(const char *name, HWND window) {
    RECT rect;
    put(name);
    put_value(" visible", (DWORD)IsWindowVisible(window));
    put_value(" iconic", (DWORD)IsIconic(window));
    put_value(" style", (DWORD)GetWindowLongA(window, GWL_STYLE));
    put_value(" ex_style", (DWORD)GetWindowLongA(window, GWL_EXSTYLE));
    GetWindowRect(window, &rect);
    put_rect(" window", &rect);
    GetClientRect(window, &rect);
    put_rect(" client", &rect);
    put_value(" front", GetForegroundWindow() == window);
    put_value(" active", GetActiveWindow() == window);
    put_value(" focus", GetFocus() == window);
    put("\r\n");
}

static inline void place(const char *name, HWND window, HWND after, int x, int y, int cx, int cy, UINT flags) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(window, after, x, y, cx, cy, flags));
    state(name, window);
}

/* 前面にする。二度目は、もう前面のときの答え。 */
static inline void take_front(HWND window) {
    call_begin("front");
    call_end("front", (DWORD)SetForegroundWindow(window));
    state("front", window);
    call_begin("front.again");
    call_end("front.again", (DWORD)SetForegroundWindow(window));
}

/*
 * 前面を取れるのは最後の入力を送ったプロセスなので、初めにマウスを 1 画素だけ動かす。クラスを登録し、隠れたウィンドウを作って記録を始める。
 */
static inline HWND open_window(void) {
    static const WCHAR NAME[] = {'S', 'a', 'k', 'e', 'U', 'n', 'i', 't', 'y', 0};
    /* INPUT_MOUSE、dx、dy、mouseData、MOUSEEVENTF_MOVE、time、dwExtraInfo。 */
    static const DWORD NUDGE[7] = {0, 1, 0, 0, 1, 0, 0};
    WNDCLASSEXW wc;
    HWND window;
    line("input", SendInput(1, NUDGE, sizeof(NUDGE)));
    wc.size = sizeof(wc);
    wc.style = 0x2Bu;
    wc.proc = unity_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = NAME;
    wc.icon_small = NULL;
    put_value("class", RegisterClassExW(&wc) != 0);
    put("\r\n");
    name_next(0, "window");
    window = CreateWindowExW(0, NAME, NAME, STYLE, (int)0x80000000, (int)0x80000000, 0x140, 0xF0, NULL, NULL, wc.instance, NULL);
    logging = 1;
    on_screen = 1;
    return window;
}

#endif
