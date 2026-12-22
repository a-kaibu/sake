/*
 * コントロールでない隠れたウィンドウ (持ち主の無い重なるウィンドウと、その子) の EnableWindow が送るメッセージ・答え・最後のエラー・様式。
 *
 * どちらも、動いているときに動かす、止める、止まっているときに止める、動かす、の順に呼ぶ。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT BOOL WINAPI IsWindowEnabled(HWND hwnd);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);

#define MARK 1234u

static int recording;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (recording) {
        put("  got msg=");
        put_hex(msg);
        put(" w=");
        put_hex(wparam);
        put(" l=");
        put_hex((DWORD)lparam);
        put(" enabled=");
        put_hex((DWORD)IsWindowEnabled(hwnd));
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void turn(const char *name, HWND hwnd, BOOL enable) {
    BOOL answer;
    DWORD error;
    put(name);
    put("\r\n");
    recording = 1;
    SetLastError(MARK);
    answer = EnableWindow(hwnd, enable);
    error = GetLastError();
    recording = 0;
    line("  ret", (DWORD)answer);
    line("  error", error);
    line("  style", (DWORD)GetWindowLongA(hwnd, -16));
}

static void turns(const char *name, HWND hwnd) {
    put(name);
    put("\r\n");
    turn("keep.on", hwnd, 1);
    turn("off", hwnd, 0);
    turn("keep.off", hwnd, 0);
    turn("on", hwnd, 1);
}

void entry(void) {
    static WNDCLASSA wc;
    HWND top;
    HWND child;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeEnableTop";
    line("class", RegisterClassA(&wc) != 0);
    top = CreateWindowExA(0, "SakeEnableTop", "top", 0x00CF0000u, 0, 0, 320, 240, NULL, NULL, wc.instance, NULL);
    child = CreateWindowExA(0, "SakeEnableTop", "child", 0x40000000u, 0, 0, 32, 24, top, NULL, wc.instance, NULL);
    line("windows", top != NULL && child != NULL);
    turns("top", top);
    turns("child", child);
    put("enabletop: exit\r\n");
    ExitProcess(42);
}
