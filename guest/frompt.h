/* WindowFromPoint のゲストの共通の部分: 届くメッセージを書く手続きと、点の下のウィンドウの名前 (`guest/frompt.c`)。 */
#include "out.h"
#include "input.h"

IMPORT HWND WINAPI WindowFromPoint(POINT point);

static HWND window, second, child, hidden, disabled, other;
static HANDLE idle;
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

static void settle(void) {
    MSG msg;
    WaitForSingleObject(idle, 100);
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
}

static HWND make(const char *name, DWORD style, int x, int y, int cx, int cy, HWND parent) {
    return CreateWindowExA(0, "SakeFromPoint", name, style, x, y, cx, cy, parent, NULL, GetModuleHandleA(NULL), NULL);
}

static void start(const char *name) {
    WNDCLASSA wc = {0};
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    put(name);
    put(": start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeFromPoint";
    RegisterClassA(&wc);
}
