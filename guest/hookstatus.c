/*
 * WH_CALLWNDPROC のフックを掛けたまま状態の帯 (msctls_statusbar32) を作るゲスト。帯は作成の引数の中身を読むので、x64 では
 * フックを呼ぶ枠がその中身を壊さないことを確かめる。作った帯の様式と、入れた文字の長さを書く。
 */
#include "out.h"
#include "user.h"

typedef void *HHOOK;
typedef LRESULT(CALLBACK *HOOKPROC)(int code, WPARAM wparam, LPARAM lparam);

IMPORT BOOL WINAPI InitCommonControlsEx(const void *controls);
IMPORT HHOOK WINAPI SetWindowsHookExA(int id, HOOKPROC function, HINSTANCE module, DWORD thread);
IMPORT BOOL WINAPI UnhookWindowsHookEx(HHOOK hook);
IMPORT LRESULT WINAPI CallNextHookEx(HHOOK hook, int code, WPARAM wparam, LPARAM lparam);
IMPORT DWORD WINAPI GetCurrentThreadId(void);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex_style, const unsigned short *class_name, const unsigned short *name, DWORD style,
                                   int x, int y, int cx, int cy, HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);

#define WH_CALLWNDPROC 4
#define SB_SETTEXTW_ 0x40Bu
#define SB_GETTEXTLENGTHW_ 0x40Cu

static LRESULT CALLBACK watching(int code, WPARAM wparam, LPARAM lparam) {
    return CallNextHookEx(NULL, code, wparam, lparam);
}

void entry(void) {
    static const DWORD controls[2] = {8, 0x4};
    static const unsigned short STATUS[] = {'m', 's', 'c', 't', 'l', 's', '_', 's', 't', 'a', 't', 'u', 's', 'b', 'a', 'r', '3', '2', 0};
    static const unsigned short ABC[] = {'a', 'b', 'c', 0};
    WNDCLASSA class_ = {0};
    HWND owner, bar;
    HHOOK hook;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("hookstatus: start\r\n");
    line("init", (DWORD)InitCommonControlsEx(controls));
    class_.proc = DefWindowProcA;
    class_.instance = GetModuleHandleA(NULL);
    class_.class_name = "SakeHookStatus";
    RegisterClassA(&class_);
    owner = CreateWindowExA(0, "SakeHookStatus", "", 0x00CF0000u, 0, 0, 600, 400, NULL, NULL, class_.instance, NULL);
    hook = SetWindowsHookExA(WH_CALLWNDPROC, watching, NULL, GetCurrentThreadId());
    line("hooked", hook != NULL);
    bar = CreateWindowExW(0, STATUS, ABC, 0x50000000u, 0, 0, 0, 0, owner, (HMENU)5, 0, 0);
    line("made", bar != NULL);
    line("style", (DWORD)GetWindowLongA(bar, -16));
    line("settext", (DWORD)SendMessageW(bar, SB_SETTEXTW_, 0, (LPARAM)ABC));
    line("length", (DWORD)SendMessageW(bar, SB_GETTEXTLENGTHW_, 0, 0));
    line("unhooked", (DWORD)UnhookWindowsHookEx(hook));
    put("hookstatus: done\r\n");
    ExitProcess(42);
}
