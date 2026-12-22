/*
 * WaitMessage のゲスト (user32)。体験版 7766 (Liar-soft) は、動画を再生する間、PeekMessageA で列を空にしては WaitMessage で次の知らせを待つ。
 *
 * - post.*: 投函した直後 (new)、取り除かずに覗いた後 (peeked。別のスレッドの次の投函まで待つ)、取り出した後 (drained。同じ)。
 * - timer.*: タイマの期限で解けるか (fire) と、その後に取り出すメッセージ。
 * - sent.*: 別のスレッドが SendMessageA してから投函するとき、待つ間に手続きが呼ばれるか、どちらで解けるか。
 * - quit.*: PostQuitMessage の後。
 *
 * 各行は答えと、前に 1234 にした最後のエラーと、別のスレッドの投函まで待ったか (waited)。ウィンドウは一度も見せない。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI WaitMessage(void);
IMPORT HANDLE WINAPI CreateThread(void *security, DWORD stack, DWORD (WINAPI *start)(void *), void *param, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD millis);
IMPORT void WINAPI Sleep(DWORD ms);

#define MARK 1234u
#define WM_APP 0x8000u
#define LATER 200u

static HWND win;
static volatile DWORD posted;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_APP || msg == WM_APP + 1 || msg == WM_TIMER) {
        put("proc=");
        put_hex(msg);
        put(" posted=");
        put_hex(posted);
        put("\r\n");
        return msg == WM_APP + 1 ? 0x77 : 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 後で投函するスレッド。param が 0 でなければ、投函の前に送る。 */
static DWORD WINAPI later(void *param) {
    Sleep(LATER);
    if (param != NULL) {
        SendMessageA(win, WM_APP + 1, 0, 0);
        Sleep(LATER);
    }
    posted = 1;
    PostMessageA(win, WM_APP, 0, 0);
    return 0;
}

static void wait(const char *name) {
    BOOL result;
    DWORD error;
    SetLastError(MARK);
    result = WaitMessage();
    error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    put(" waited=");
    put_hex(posted);
    put("\r\n");
}

static void wait_later(const char *name, void *param) {
    HANDLE thread;
    posted = 0;
    thread = CreateThread(NULL, 0, later, param, 0, NULL);
    wait(name);
    WaitForSingleObject(thread, param == NULL ? 5000 : 0);
    if (param == NULL) {
        CloseHandle(thread);
    }
    posted = 0;
}

static void drain(const char *name) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        put(name);
        put(" got=");
        put_hex(msg.message);
        put("\r\n");
        if (msg.message != 0x0012u) {
            DispatchMessageA(&msg);
        }
    }
}

void entry(void) {
    WNDCLASSA wc;
    MSG msg;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("waitmsg: start\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeWaitMessage";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "SakeWaitMessage", "waitmsg", 0x80000000u, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
    PostMessageA(win, WM_APP, 0, 0);
    wait("post.new");
    wait("post.again");
    PeekMessageA(&msg, NULL, 0, 0, 0);
    wait_later("post.peeked", NULL);
    drain("post.peeked");
    wait_later("post.drained", NULL);
    drain("post.drained");
    SetTimer(win, 1, 50, NULL);
    wait("timer.fire");
    KillTimer(win, 1);
    drain("timer");
    wait_later("sent", (void *)1);
    drain("sent");
    Sleep(2 * LATER);
    posted = 0;
    drain("sent.rest");
    PostQuitMessage(7);
    wait("quit.new");
    drain("quit");
    DestroyWindow(win);
    put("waitmsg: end\r\n");
    ExitProcess(42);
}
