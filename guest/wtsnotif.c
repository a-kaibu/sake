/*
 * セッションの通知の登録の縦断シナリオ (wtsapi32 の WTSRegisterSessionNotification・WTSUnRegisterSessionNotification)。
 * 体験版 a3fd は LoadLibraryA("wtsapi32.dll") と GetProcAddress で引いて WTSRegisterSessionNotification(窓, 0) を呼ぶ。
 *
 * 登録の間に手続きへ来たメッセージの数も書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef BOOL(WINAPI *REGISTER)(HWND hwnd, DWORD flags);
typedef BOOL(WINAPI *UNREGISTER)(HWND hwnd);

#define MARK 1234u

static DWORD messages;
static REGISTER enroll;
static UNREGISTER leave;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    messages++;
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void answer(const char *name, BOOL result) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    put(" messages=");
    put_hex(messages);
    put("\r\n");
}

static void enter(const char *name, HWND hwnd, DWORD flags) {
    BOOL result;
    messages = 0;
    SetLastError(MARK);
    result = enroll(hwnd, flags);
    answer(name, result);
}

static void exit_from(const char *name, HWND hwnd) {
    BOOL result;
    messages = 0;
    SetLastError(MARK);
    result = leave(hwnd);
    answer(name, result);
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND window;
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("loaded.before", GetModuleHandleA("wtsapi32.dll") != NULL);
    SetLastError(MARK);
    module = LoadLibraryA("wtsapi32.dll");
    line("load", module != NULL);
    line("load.error", GetLastError());
    SetLastError(MARK);
    enroll = (REGISTER)GetProcAddress(module, "WTSRegisterSessionNotification");
    line("proc.register", enroll != NULL);
    line("proc.register.error", GetLastError());
    leave = (UNREGISTER)GetProcAddress(module, "WTSUnRegisterSessionNotification");
    line("proc.unregister", leave != NULL);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeWts";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeWts", "wts", WS_POPUP, 0, 0, 10, 10, NULL, NULL, instance, NULL);
    line("window", window != NULL);
    exit_from("unregister.before", window);
    enter("register.null", NULL, 0);
    enter("register.flags2", window, 2);
    enter("register.this", window, 0);
    enter("register.again", window, 0);
    enter("register.all", window, 1);
    exit_from("unregister", window);
    exit_from("unregister.again", window);
    exit_from("unregister.third", window);
    exit_from("unregister.fourth", window);
    exit_from("unregister.null", NULL);
    enter("register.left", window, 0);
    messages = 0;
    SetLastError(MARK);
    answer("destroy", DestroyWindow(window));
    enter("register.destroyed", window, 0);
    exit_from("unregister.destroyed", window);
    put("wtsnotif: exit\r\n");
    ExitProcess(42);
}
