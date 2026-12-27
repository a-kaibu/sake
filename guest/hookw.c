/*
 * SetWindowsHookExW の引数と、WH_GETMESSAGE のフックが見る文字のメッセージ (掛けた関数と取り出す関数の文字の種類の組)。
 * WINNLSGetEnableStatus と WaitForInputIdle の自分のプロセスへの答えも書く。user.h の MSG は 32 ビットの形なので、
 * フックの見るメッセージは 32 ビット版だけが書く。
 */
#include "out.h"
#include "user.h"

typedef void *HHOOK;
typedef LRESULT(CALLBACK *HOOKPROC)(int code, WPARAM wparam, LPARAM lparam);

IMPORT HHOOK WINAPI SetWindowsHookExA(int id, HOOKPROC function, HINSTANCE module, DWORD thread);
IMPORT HHOOK WINAPI SetWindowsHookExW(int id, HOOKPROC function, HINSTANCE module, DWORD thread);
IMPORT BOOL WINAPI UnhookWindowsHookEx(HHOOK hook);
IMPORT LRESULT WINAPI CallNextHookEx(HHOOK hook, int code, WPARAM wparam, LPARAM lparam);
IMPORT DWORD WINAPI GetCurrentThreadId(void);
IMPORT BOOL WINAPI PostThreadMessageA(DWORD thread, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI PostThreadMessageW(DWORD thread, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI GetMessageW(MSG *msg, HWND hwnd, UINT first, UINT last);
IMPORT BOOL WINAPI WINNLSGetEnableStatus(HWND hwnd);
IMPORT DWORD WINAPI WaitForInputIdle(HANDLE process, DWORD timeout);

#define MARK 1234u
#define WH_GETMESSAGE 3
#define WM_CHAR_ 0x102u
#define WM_APP 0x8000u

static void say(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    line(" returned", value);
    put(name);
    line(" error", error);
}

#ifdef __x86_64__
static LRESULT CALLBACK seen(int code, WPARAM wparam, LPARAM lparam) {
    return CallNextHookEx(NULL, code, wparam, lparam);
}
#else
static LRESULT CALLBACK seen(int code, WPARAM wparam, LPARAM lparam) {
    MSG *msg = (MSG *)lparam;
    if (msg->message == WM_CHAR_ || msg->message >= WM_APP) {
        line(" hook message", msg->message);
        line(" hook wparam", msg->wparam);
    }
    return CallNextHookEx(NULL, code, wparam, lparam);
}

static void sent(const char *name, BOOL wide_post, BOOL wide_get, UINT message, WPARAM wparam) {
    MSG msg;
    put("[");
    put(name);
    put("]\r\n");
    if (wide_post) {
        PostThreadMessageW(GetCurrentThreadId(), message, wparam, 0);
    } else {
        PostThreadMessageA(GetCurrentThreadId(), message, wparam, 0);
    }
    if (wide_get) {
        GetMessageW(&msg, NULL, 0, 0);
    } else {
        GetMessageA(&msg, NULL, 0, 0);
    }
    line(" got", msg.wparam);
}
#endif

void entry(void) {
    DWORD thread;
    HHOOK hook;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    thread = GetCurrentThreadId();
    SetLastError(MARK);
    say("enable", (DWORD)WINNLSGetEnableStatus(NULL));
    SetLastError(MARK);
    say("idle", WaitForInputIdle((HANDLE)-1, 0));
    SetLastError(MARK);
    say("idle_null", WaitForInputIdle(NULL, 0));
    SetLastError(MARK);
    say("no_function", SetWindowsHookExW(WH_GETMESSAGE, NULL, NULL, thread) != 0);
    SetLastError(MARK);
    say("bad_kind", SetWindowsHookExW(99, seen, NULL, thread) != 0);
    SetLastError(MARK);
    say("no_module", SetWindowsHookExW(WH_GETMESSAGE, seen, NULL, 0) != 0);
    SetLastError(MARK);
    say("no_thread", SetWindowsHookExW(WH_GETMESSAGE, seen, NULL, 0x7FFFFFF0) != 0);
    SetLastError(MARK);
    hook = SetWindowsHookExW(WH_GETMESSAGE, seen, NULL, thread);
    say("installed", hook != 0);
#ifndef __x86_64__
    sent("w_wa_ga", 1, 0, WM_CHAR_, 0x41);
    sent("w_wa_gw", 1, 1, WM_CHAR_, 0x41);
    sent("w_pa_gw", 0, 1, WM_CHAR_, 0x42);
    sent("w_app", 1, 1, WM_APP + 1, 0x3042);
#endif
    SetLastError(MARK);
    say("unhooked", (DWORD)UnhookWindowsHookEx(hook));
    SetLastError(MARK);
    hook = SetWindowsHookExA(WH_GETMESSAGE, seen, NULL, thread);
    say("installed_a", hook != 0);
#ifndef __x86_64__
    sent("a_wa_ga", 1, 0, WM_CHAR_, 0x43);
        sent("a_pa_gw", 0, 1, WM_CHAR_, 0x44);
#endif
    UnhookWindowsHookEx(hook);
    CreateWindowExA(0, "Static", "idle", 0, 0, 0, 10, 10, NULL, NULL, NULL, NULL);
    SetLastError(MARK);
    say("idle_window", WaitForInputIdle((HANDLE)-1, 0));
    SetLastError(MARK);
    say("idle_window_wait", WaitForInputIdle((HANDLE)-1, 50));
    ExitProcess(42);
}
