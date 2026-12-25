/*
 * 取り出しが最後のエラーを変えるメッセージを確かめるゲスト (user32)。DirectShow の部品は、待ち終わりに登録したメッセージ AMUnblock を自分の
 * 列へ積み、取り除く PeekMessageA で外す (体験版 47d8)。
 *
 * メッセージの番号 (WM_NULL、WM_USER の範囲、WM_APP の範囲、登録した二つ) を、スレッドの列へ (thread) とウィンドウへ (window) 投函して、
 * PeekMessageA・PeekMessageW の取り除かない覗き (look) と取り除く取り出し (take)、GetMessageA・GetMessageW (get)、DispatchMessageA
 * (dispatch) の答えと、前に 1234 にした最後のエラーを書く。番号の選び方のある取り出しは range。登録した番号は起動ごとに違うので
 * 書かない。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI PeekMessageW(MSG *msg, HWND hwnd, UINT first, UINT last, UINT remove);
IMPORT BOOL WINAPI GetMessageW(MSG *msg, HWND hwnd, UINT first, UINT last);
IMPORT BOOL WINAPI PostThreadMessageA(DWORD thread, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT UINT WINAPI RegisterWindowMessageA(LPCSTR name);

#define MARK 1234u

typedef BOOL(WINAPI *PEEK)(MSG *msg, HWND hwnd, UINT first, UINT last, UINT remove);
typedef BOOL(WINAPI *GET)(MSG *msg, HWND hwnd, UINT first, UINT last);

static HWND win;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (wparam == 5) { return 0; }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void row(const char *name, DWORD value, const MSG *m) {
    DWORD error = GetLastError();
    put("  ");
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    if (m != NULL) {
        put(" wparam=");
        put_hex((DWORD)m->wparam);
    }
    put("\r\n");
}

static void post(BOOL thread, UINT message) {
    if (thread) {
        PostThreadMessageA(GetCurrentThreadId(), message, 5, 6);
    } else {
        PostMessageA(win, message, 5, 6);
    }
}

static void takes(PEEK peek, GET get, BOOL thread, UINT message) {
    MSG m;
    BOOL got;
    LRESULT answer;
    post(thread, message);
    SetLastError(MARK);
    got = peek(&m, NULL, 0, 0, PM_NOREMOVE);
    row("look", (DWORD)got, &m);
    SetLastError(MARK);
    got = peek(&m, NULL, 0, 0, PM_REMOVE);
    row("take", (DWORD)got, &m);
    SetLastError(MARK);
    answer = DispatchMessageA(&m);
    row("dispatch", (DWORD)answer, NULL);
    post(thread, message);
    SetLastError(MARK);
    got = peek(&m, thread ? (HWND)-1 : win, message, message, PM_REMOVE);
    row("range", (DWORD)got, &m);
    post(thread, message);
    SetLastError(MARK);
    got = get(&m, NULL, 0, 0);
    row("get", (DWORD)got, &m);
}

void entry(void) {
    static const char *const names[5] = {"null", "user", "app", "registered", "unblock"};
    WNDCLASSA wc = {0};
    UINT messages[5];
    MSG m;
    int i, thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("takeerr: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "takeerr";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "takeerr", "takeerr", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) { DispatchMessageA(&m); }
    messages[0] = 0;
    messages[1] = 0x0407u;
    messages[2] = 0x8001u;
    messages[3] = RegisterWindowMessageA("sake takeerr");
    messages[4] = RegisterWindowMessageA("AMUnblock");
    for (i = 0; i < 5; i++) {
        for (thread = 0; thread < 2; thread++) {
            put(names[i]);
            put(thread ? " thread A\r\n" : " window A\r\n");
            takes(PeekMessageA, GetMessageA, thread, messages[i]);
            put(names[i]);
            put(thread ? " thread W\r\n" : " window W\r\n");
            takes(PeekMessageW, GetMessageW, thread, messages[i]);
        }
    }
    DestroyWindow(win);
    put("takeerr: done\r\n");
    ExitProcess(42);
}
