/*
 * WindowFromPoint の縦断シナリオ (体験版 35b2 の Unity が毎フレーム使う): 当たりのウィンドウの手続きへ届くメッセージ、
 * WM_NCHITTEST の答えの効き方、子・隠れた子・使えない子、別のスレッドのウィンドウ、破棄したウィンドウ。
 *
 * GetCursorInfo の旗とカーソル、RegisterDeviceNotificationW の種類と大きさも書く。
 */
#include "out.h"
#include "input.h"

typedef struct { DWORD size, flags; HANDLE cursor; POINT at; } CURSORINFO;

IMPORT HWND WINAPI WindowFromPoint(POINT point);
IMPORT BOOL WINAPI GetCursorInfo(CURSORINFO *info);
IMPORT HANDLE WINAPI GetCursor(void);
IMPORT int WINAPI ShowCursor(BOOL show);
IMPORT HANDLE WINAPI RegisterDeviceNotificationW(HANDLE to, void *filter, DWORD flags);

#define WS_CHILD 0x40000000u
#define WS_VISIBLE 0x10000000u
#define WS_DISABLED 0x08000000u

static HWND window, second, child, hidden, disabled, other;
static HANDLE idle, go, up;
static int logging;
static LRESULT answer = 1;

static void word(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static const char *name_of(HWND hwnd) {
    return !hwnd ? "0" : hwnd == window ? "window" : hwnd == second ? "second" : hwnd == child ? "child" : hwnd == hidden ? "hidden"
        : hwnd == disabled ? "disabled" : hwnd == other ? "other" : "?";
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging) {
        put("  proc ");
        put(name_of(hwnd));
        word(" msg", msg);
        word(" wparam", wparam);
        word(" lparam", (DWORD)lparam);
        put("\r\n");
        if (msg == WM_NCHITTEST && hwnd == window) {
            return answer;
        }
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void from(const char *name, LONG x, LONG y) {
    POINT at;
    HWND found;
    DWORD error;
    at.x = x;
    at.y = y;
    put(name);
    put("\r\n");
    SetLastError(1234u);
    logging = 1;
    found = WindowFromPoint(at);
    logging = 0;
    error = GetLastError();
    put("  found=");
    put(name_of(found));
    word(" error", error);
    put("\r\n");
}

static DWORD WINAPI peer(LPVOID parameter) {
    MSG msg;
    (void)parameter;
    other = CreateWindowExA(8, "SakeFromPoint", "other", WS_POPUP, 400, 100, 50, 50, NULL, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(other, 4);
    SetEvent(up);
    while (WaitForSingleObject(go, 10) != 0) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
    }
    return 0;
}

static void settle(void) {
    MSG msg;
    WaitForSingleObject(idle, 100);
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
}

static void cursor(const char *name) {
    CURSORINFO info;
    info.size = 20;
    info.flags = 77;
    info.cursor = (HANDLE)1;
    put(name);
    word(" got", (DWORD)GetCursorInfo(&info));
    word(" flags", info.flags);
    word(" current", info.cursor == GetCursor());
    word(" some", info.cursor != NULL);
    put("\r\n");
}

static void notify(const char *name, DWORD size, DWORD type, DWORD flags) {
    DWORD filter[32];
    HANDLE got;
    UINT i;
    for (i = 0; i < 32; i++) {
        filter[i] = 0;
    }
    filter[0] = size;
    filter[1] = type;
    SetLastError(1234u);
    got = RegisterDeviceNotificationW(window, filter, flags);
    put(name);
    word(" size", size);
    word(" type", type);
    word(" flags", flags);
    word(" some", got != NULL);
    word(" error", GetLastError());
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc = {0};
    HINSTANCE instance = GetModuleHandleA(NULL);
    DWORD i;
    int shown;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    go = CreateEventA(NULL, TRUE, FALSE, NULL);
    up = CreateEventA(NULL, TRUE, FALSE, NULL);
    put("frompt: start\r\n");
    wc.proc = proc;
    wc.instance = instance;
    wc.class_name = "SakeFromPoint";
    RegisterClassA(&wc);
    second = CreateWindowExA(8, "SakeFromPoint", "second", WS_POPUP, 80, 80, 300, 300, NULL, NULL, instance, NULL);
    window = CreateWindowExA(8, "SakeFromPoint", "window", WS_POPUP, 100, 100, 200, 200, NULL, NULL, instance, NULL);
    child = CreateWindowExA(0, "SakeFromPoint", "child", WS_CHILD | WS_VISIBLE, 10, 10, 50, 50, window, NULL, instance, NULL);
    hidden = CreateWindowExA(0, "SakeFromPoint", "hidden", WS_CHILD, 70, 10, 50, 50, window, NULL, instance, NULL);
    disabled = CreateWindowExA(0, "SakeFromPoint", "disabled", WS_CHILD | WS_VISIBLE | WS_DISABLED, 130, 10, 50, 50, window, NULL, instance, NULL);
    ShowWindow(second, 4);
    ShowWindow(window, 4);
    CreateThread(NULL, 0, peer, NULL, 0, NULL);
    WaitForSingleObject(up, 5000);
    settle();
    from("client", 150, 250);
    answer = 2;
    from("caption", 150, 250);
    answer = 0;
    from("nowhere", 150, 250);
    answer = -2;
    from("error", 150, 250);
    answer = -1;
    from("transparent", 150, 250);
    from("transparent.child", 120, 120);
    answer = 1;
    from("child", 120, 120);
    from("hidden", 180, 120);
    from("disabled", 240, 120);
    from("second", 90, 90);
    from("other", 410, 110);
    cursor("cursor");
    shown = ShowCursor(FALSE);
    line("  shown", (DWORD)(shown >= 0));
    while (ShowCursor(FALSE) >= -1) {
    }
    cursor("cursor.hidden");
    while (ShowCursor(TRUE) < 0) {
    }
    cursor("cursor.shown");
    for (i = 0; i < 8; i++) {
        if (i != 6) {
            notify("notify.type", 32, i, 0);
        }
    }
    notify("notify.size", 0, 5, 0);
    notify("notify.size", 3, 5, 0);
    notify("notify.size", 12, 5, 0);
    notify("notify.size", 100, 5, 0);
    notify("notify.size", 0x7FFFFFFF, 5, 0);
    notify("notify.flags", 32, 5, 2);
    notify("notify.flags", 32, 5, 3);
    notify("notify.flags", 32, 5, 16);
    SetEvent(go);
    DestroyWindow(window);
    from("destroyed", 150, 250);
    put("frompt: end\r\n");
    ExitProcess(42);
}
