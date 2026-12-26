/*
 * SendMessageTimeoutA・SendMessageTimeoutW・ShowWindowAsync・SetProcessDPIAware (user32) の、同じスレッドでの振る舞い。
 *
 * 呼び出しごとに、手続きが受けたメッセージ、答え、最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI ShowWindowAsync(HWND hwnd, int show);
IMPORT BOOL WINAPI SetProcessDPIAware(void);
IMPORT BOOL WINAPI IsProcessDPIAware(void);
IMPORT LRESULT WINAPI SendMessageTimeoutA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam, UINT flags, UINT timeout,
                                         DWORD *result);
IMPORT LRESULT WINAPI SendMessageTimeoutW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam, UINT flags, UINT timeout,
                                         DWORD *result);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);

#define MARK 1234u
#define UNTOUCHED 0x55555555u

static BOOL watching;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (watching && msg != 0x7Fu && msg != 0xAEu) {
        put(" ");
        put_hex(msg);
        put("(");
        put_hex((DWORD)wparam);
        put(")");
    }
    if (msg >= WM_APP) {
        SetLastError(2468);
        return (LRESULT)(wparam + 100);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void call(const char *what) {
    put(what);
    put(":");
    watching = TRUE;
    SetLastError(MARK);
}

static void answered(DWORD value, DWORD result) {
    DWORD error = GetLastError();
    watching = FALSE;
    put(" = ");
    put_hex(value);
    put(" result ");
    put_hex(result);
    put(" ");
    put_hex(error);
    put("\r\n");
}

static void drain(const char *what) {
    MSG msg;
    int left = 64;
    call(what);
    while (left > 0 && PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        left--;
        DispatchMessageA(&msg);
    }
    watching = FALSE;
    put("\r\n");
}

static void send(const char *what, BOOL wide, HWND window, UINT msg, UINT flags, UINT timeout, BOOL with_result) {
    DWORD result = UNTOUCHED;
    DWORD value;
    call(what);
    value = (DWORD)(wide ? SendMessageTimeoutW : SendMessageTimeoutA)(window, msg, 5, 0, flags, timeout,
                                                                     with_result ? &result : NULL);
    answered(value != 0, result);
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND window, gone;
    BOOL first, second;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sendtimeout: start\r\n");

    call("dpi.before");
    answered(IsProcessDPIAware(), 0);
    call("dpi.set");
    first = SetProcessDPIAware();
    answered(first, 0);
    call("dpi.after");
    answered(IsProcessDPIAware(), 0);
    call("dpi.again");
    second = SetProcessDPIAware();
    answered(second, 0);

    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SendTimeout";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SendTimeout", "s", WS_POPUP, 10, 10, 60, 40, NULL, NULL, wc.instance, NULL);
    gone = CreateWindowExA(0, "SendTimeout", "g", WS_POPUP, 10, 10, 60, 40, NULL, NULL, wc.instance, NULL);
    DestroyWindow(gone);

    send("a.normal", FALSE, window, WM_APP, 0, 1000, TRUE);
    send("w.normal", TRUE, window, WM_APP, 0, 1000, TRUE);
    send("a.block", FALSE, window, WM_APP, 1, 1000, TRUE);
    send("a.abort", FALSE, window, WM_APP, 2, 1000, TRUE);
    send("a.notimeout", FALSE, window, WM_APP, 8, 1000, TRUE);
    send("a.zero", FALSE, window, WM_APP, 0, 0, TRUE);
    send("a.noresult", FALSE, window, WM_APP, 0, 1000, FALSE);
    send("a.gone", FALSE, gone, WM_APP, 0, 1000, TRUE);
    send("w.gone", TRUE, gone, WM_APP, 0, 1000, TRUE);

    call("async.show");
    answered(ShowWindowAsync(window, 4), (DWORD)IsWindowVisible(window));
    drain("async.show.pump");
    call("async.show.again");
    answered(ShowWindowAsync(window, 4), (DWORD)IsWindowVisible(window));
    drain("async.again.pump");
    call("async.hide");
    answered(ShowWindowAsync(window, 0), (DWORD)IsWindowVisible(window));
    drain("async.hide.pump");
    call("async.gone");
    answered(ShowWindowAsync(gone, 4), 0);

    put("sendtimeout: end\r\n");
    ExitProcess(42);
}
