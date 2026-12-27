/*
 * ShowWindowAsync のゲスト (user32)。見せる・隠すを列に積み、取り出すときに行う順と、呼んだ時の答えを確かめる。
 *
 * - own.*: 呼んだスレッドのウィンドウ。呼んだ直後は見えず、PeekMessageA がメッセージを処理するときに変わる。
 *   投函したメッセージ (WM_APP) との順と、GetQueueStatus の印も書く。
 * - other.*: 別のスレッドのウィンドウ。持ち主のスレッドが取り出すまで変わらない。
 * - gone.*: 壊したウィンドウ。
 * - proc.*: 見せる・隠すときに手続きが受けたメッセージ。
 *
 * - own.filter: 投函の無い列を番号の範囲で絞って覗いても行う。
 *
 * ウィンドウは活性にならない指定 (SW_SHOWNA と SW_HIDE) だけで扱い、シェルが何も送らないように WS_EX_TOOLWINDOW にする。
 * WM_ERASEBKGND の wParam (DC) は毎回違うので 0 と書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI ShowWindowAsync(HWND hwnd, int command);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT DWORD WINAPI GetQueueStatus(UINT flags);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);

#ifndef WS_EX_TOOLWINDOW
#define WS_EX_TOOLWINDOW 0x80u
#endif
#define MARK 1234u
#define WM_APP 0x8000u
#define QS_ALLINPUT 0x04FFu

static int logging;
static HWND other;
static HANDLE ready, go, done;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging) {
        put("proc.");
        put_hex(msg);
        put(" ");
        put_hex(msg == 0x14u ? 0u : (DWORD)wparam);
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void row(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static void look(const char *name, HWND hwnd) {
    put(name);
    put(" visible=");
    put_hex((DWORD)IsWindowVisible(hwnd));
    put(" status=");
    put_hex(GetQueueStatus(QS_ALLINPUT));
    put("\r\n");
    SetLastError(MARK);
}

static void take(const char *name) {
    MSG m;
    BOOL got;
    SetLastError(MARK);
    got = PeekMessageA(&m, NULL, 0, 0, PM_REMOVE);
    row(name, (DWORD)got);
    if (got) {
        line("  message", m.message);
        DispatchMessageA(&m);
    }
}

static void drain(void) {
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&m);
    }
}

static HWND create(void) {
    return CreateWindowExA(WS_EX_TOOLWINDOW, "showasync", "showasync", WS_POPUP, 0, 0, 10, 10, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

static DWORD WINAPI owner(LPVOID parameter) {
    MSG m;
    (void)parameter;
    other = create();
    SetEvent(ready);
    WaitForSingleObject(go, 0xFFFFFFFFu);
    look("other.owner.before", other);
    PeekMessageA(&m, NULL, 0, 0, PM_NOREMOVE);
    look("other.owner.after", other);
    SetEvent(done);
    return 0;
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND win;
    HANDLE thread;
    DWORD id;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showasync: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "showasync";
    RegisterClassA(&wc);
    win = create();
    drain();
    GetQueueStatus(QS_ALLINPUT);
    logging = 1;

    SetLastError(MARK);
    row("own.show", (DWORD)ShowWindowAsync(win, 8));
    look("own.called", win);
    PostMessageA(win, WM_APP, 1, 0);
    take("own.take");
    look("own.taken", win);
    drain();
    look("own.drained", win);

    row("own.again", (DWORD)ShowWindowAsync(win, 8));
    look("own.again.called", win);
    take("own.again.take");
    look("own.again.taken", win);

    PostMessageA(win, WM_APP, 2, 0);
    row("own.hide", (DWORD)ShowWindowAsync(win, 0));
    look("own.hide.called", win);
    take("own.hide.take");
    look("own.hide.taken", win);
    drain();

    row("own.twice.show", (DWORD)ShowWindowAsync(win, 8));
    row("own.twice.hide", (DWORD)ShowWindowAsync(win, 0));
    look("own.twice.called", win);
    take("own.twice.take");
    look("own.twice.taken", win);
    drain();

    row("own.filter", (DWORD)ShowWindowAsync(win, 8));
    {
        MSG m;
        row("own.filter.take", (DWORD)PeekMessageA(&m, NULL, WM_APP, WM_APP, PM_REMOVE));
    }
    look("own.filter.taken", win);
    drain();

    ready = CreateEventA(NULL, FALSE, FALSE, NULL);
    go = CreateEventA(NULL, FALSE, FALSE, NULL);
    done = CreateEventA(NULL, FALSE, FALSE, NULL);
    logging = 0;
    thread = CreateThread(NULL, 0, owner, NULL, 0, &id);
    WaitForSingleObject(ready, 0xFFFFFFFFu);
    logging = 1;
    SetLastError(MARK);
    row("other.show", (DWORD)ShowWindowAsync(other, 8));
    look("other.called", other);
    SetEvent(go);
    WaitForSingleObject(done, 0xFFFFFFFFu);
    WaitForSingleObject(thread, 0xFFFFFFFFu);

    logging = 0;
    DestroyWindow(win);
    SetLastError(MARK);
    row("gone.show", (DWORD)ShowWindowAsync(win, 8));
    row("null.show", (DWORD)ShowWindowAsync(NULL, 8));
    put("showasync: end\r\n");
    ExitProcess(42);
}
