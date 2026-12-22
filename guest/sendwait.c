/*
 * DirectShow の部品の、送られたメッセージだけを渡す待ちのゲスト (user32)。動画の部品 (体験版 47d8 の BGI.exe の中の基底クラス) は、別の
 * スレッドを待つ間に MsgWaitForMultipleObjects を QS_SENDMESSAGE か QS_SENDMESSAGE | QS_POSTMESSAGE で 10 ミリ秒ずつ呼び、解けるたびに
 * 取り除かない PeekMessageA で送られたメッセージを渡す。待ち終わると、列に投函が残っていれば、登録したメッセージ AMUnblock を自分の列へ
 * 積み直して、消えた新しい印を立て直す。
 *
 * 待つ種類 40 と 48 のそれぞれで:
 * - empty.*: 列が空のとき (0 ミリ秒と 10 ミリ秒)。
 * - post.*: 投函した直後 (new)、もう一度 (again)、取り除かずに覗いた後 (peeked)、取り出した後 (drained)。
 * - event.*: シグナルのイベントと投函 (both)、投函だけ (message)、イベントだけ (only)。二つの対象の後のもの (second)。
 * - timer.*: タイマの期限の後 (due)。
 * - quit.*: PostQuitMessage の後 (new) と取り出した後 (after)。
 * - later.*: 待つ間に別のスレッドが投函するとき (post) と送るとき (sent)。sent の後は、もう一度 (again)、取り除かずに覗く (peek)、
 *   送ったスレッドの終わりまで (exit)。
 *
 * 続けて、待ち終わりの手順 (unblock.*): GetQueueStatus の上の 16 ビット、ウィンドウ -1 の選び方の PeekMessageA、PostThreadMessageA と、その後の
 * 待ちと取り出し。any.*・two.* はスレッドへ積んだメッセージの選び方ごとの取り出し。none.* は無いスレッドへの PostThreadMessageA。
 *
 * 最後に、描き直しの要る見えるウィンドウだけがあるときの待ち (paint.*)。
 *
 * 各行は答えと、前に 1234 にした最後のエラー。
 */
#include "out.h"
#include "user.h"

IMPORT DWORD WINAPI MsgWaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD millis, DWORD mask);
IMPORT DWORD WINAPI GetQueueStatus(UINT flags);
IMPORT BOOL WINAPI PostThreadMessageA(DWORD thread, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT UINT WINAPI RegisterWindowMessageA(LPCSTR name);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);

#define MARK 1234u
#define WM_APP 0x8000u
#define QS_POSTMESSAGE 0x0008u
#define QS_SENDMESSAGE 0x0040u
#define LATER 200u
#define LONG_WAIT 1000u
#define SW_SHOWNORMAL 1

static HWND win;
static DWORD mask;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_APP || msg == WM_APP + 1) {
        put(" proc=");
        put_hex(msg);
        put(" ");
        put_hex((DWORD)wparam);
        put("\r\n");
        return msg == WM_APP + 1 ? 0x77 : 0;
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
}

static void wait(const char *name, DWORD count, const HANDLE *handles, DWORD millis) {
    DWORD got;
    SetLastError(MARK);
    got = MsgWaitForMultipleObjects(count, handles, FALSE, millis, mask);
    row(name, got);
}

static void peek(const char *name, HWND from, UINT message, UINT how) {
    MSG m;
    BOOL got;
    SetLastError(MARK);
    got = PeekMessageA(&m, from, message, message, how);
    row(name, (DWORD)got);
    if (got) {
        put(" window=");
        put_hex(m.hwnd != NULL);
        put(" wparam=");
        put_hex((DWORD)m.wparam);
        put(" lparam=");
        put_hex((DWORD)m.lparam);
        put("\r\n");
    }
}

static void drain(void) {
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&m);
    }
}

static DWORD WINAPI poster(LPVOID parameter) {
    (void)parameter;
    Sleep(LATER);
    PostMessageA(win, WM_APP, 7, 0);
    return 0;
}

static DWORD WINAPI sender(LPVOID parameter) {
    (void)parameter;
    Sleep(LATER);
    return (DWORD)SendMessageA(win, WM_APP + 1, 8, 0);
}

static HWND make(void) {
    return CreateWindowExA(0, "sendwait", "sendwait", WS_POPUP, 0, 0, 10, 10, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

static void waits(DWORD kinds) {
    HANDLE pair[2], thread;
    DWORD id;
    MSG m;
    mask = kinds;
    line("mask", mask);
    drain();
    pair[0] = CreateEventA(NULL, TRUE, TRUE, NULL);
    pair[1] = CreateEventA(NULL, TRUE, TRUE, NULL);

    wait("empty.0", 0, NULL, 0);
    wait("empty.10", 0, NULL, 10);

    PostMessageA(win, WM_APP, 1, 0);
    wait("post.new", 0, NULL, 0);
    wait("post.again", 0, NULL, 0);
    PeekMessageA(&m, NULL, 0, 0, PM_NOREMOVE);
    wait("post.peeked", 0, NULL, 0);
    drain();
    wait("post.drained", 0, NULL, 0);

    PostMessageA(win, WM_APP, 2, 0);
    wait("event.both", 1, pair, 0);
    ResetEvent(pair[0]);
    wait("event.message", 1, pair, 0);
    drain();
    wait("event.second", 2, pair, 0);
    ResetEvent(pair[1]);
    wait("event.none", 2, pair, 10);
    SetEvent(pair[0]);
    wait("event.only", 1, pair, 0);
    ResetEvent(pair[0]);

    SetTimer(win, 9, 10, NULL);
    Sleep(100);
    wait("timer.due", 0, NULL, 0);
    KillTimer(win, 9);
    drain();

    PostQuitMessage(3);
    wait("quit.new", 0, NULL, 0);
    PeekMessageA(&m, NULL, 0, 0, PM_REMOVE);
    line("quit.message", m.message);
    wait("quit.after", 0, NULL, 0);

    thread = CreateThread(NULL, 0, poster, NULL, 0, &id);
    wait("later.post", 1, pair, LONG_WAIT);
    WaitForSingleObject(thread, 5000);
    CloseHandle(thread);
    drain();

    thread = CreateThread(NULL, 0, sender, NULL, 0, &id);
    wait("later.sent", 1, &thread, 5000);
    wait("later.again", 1, &thread, 5000);
    peek("later.peek", NULL, 0, PM_NOREMOVE);
    wait("later.exit", 1, &thread, 5000);
    CloseHandle(thread);
    drain();
    CloseHandle(pair[0]);
    CloseHandle(pair[1]);
}

static void status(const char *name) {
    DWORD got;
    SetLastError(MARK);
    got = GetQueueStatus(QS_POSTMESSAGE);
    row(name, got >> 16);
}

static void unblock(void) {
    UINT wake = RegisterWindowMessageA("AMUnblock");
    BOOL got;
    mask = QS_SENDMESSAGE | QS_POSTMESSAGE;
    put("unblock\r\n");
    drain();
    status("status.empty");
    PostMessageA(win, WM_APP, 4, 0);
    peek("status.peek", NULL, 0, PM_NOREMOVE);
    status("status.left");
    wait("status.wait", 0, NULL, 0);
    peek("old.none", (HWND)-1, wake, PM_REMOVE);
    SetLastError(MARK);
    got = PostThreadMessageA(GetCurrentThreadId(), wake, 5, 6);
    row("post", (DWORD)got);
    wait("post.wait", 0, NULL, 0);
    status("post.status");
    peek("old.window", win, wake, PM_REMOVE);
    peek("old.app", (HWND)-1, WM_APP, PM_NOREMOVE);
    peek("old.found", (HWND)-1, wake, PM_REMOVE);
    peek("old.again", (HWND)-1, wake, PM_REMOVE);
    PostThreadMessageA(GetCurrentThreadId(), wake, 7, 8);
    peek("any.look", (HWND)-1, wake, PM_NOREMOVE);
    peek("any.look.again", (HWND)-1, wake, PM_NOREMOVE);
    peek("any.found", NULL, wake, PM_REMOVE);
    PostThreadMessageA(GetCurrentThreadId(), wake, 9, 10);
    PostThreadMessageA(GetCurrentThreadId(), wake, 11, 12);
    peek("two.first", (HWND)-1, wake, PM_REMOVE);
    peek("two.second", (HWND)-1, wake, PM_REMOVE);
    status("old.status");
    drain();
    status("drained.status");
    SetLastError(MARK);
    got = PostThreadMessageA(0, wake, 0, 0);
    row("none.zero", (DWORD)got);
    SetLastError(MARK);
    got = PostThreadMessageA(1, wake, 0, 0);
    row("none.odd", (DWORD)got);
}

/* 見せた後しばらくは、シェルがアイコンなどを尋ねるメッセージを送る。それが済んでから、描き直しだけがある列を待つ。 */
static void paints(void) {
    HWND shown = make();
    MSG m;
    int i;
    ShowWindow(shown, SW_SHOWNORMAL);
    for (i = 0; i < 100; i++) {
        drain();
        Sleep(20);
    }
    for (i = 0; i < 2; i++) {
        mask = i == 0 ? QS_SENDMESSAGE : QS_SENDMESSAGE | QS_POSTMESSAGE;
        line("mask", mask);
        InvalidateRect(shown, NULL, TRUE);
        PeekMessageA(&m, NULL, 0, 0, PM_NOREMOVE);
        line("paint.message", m.message);
        InvalidateRect(shown, NULL, TRUE);
        wait("paint.need", 0, NULL, 10);
        drain();
    }
    DestroyWindow(shown);
}

void entry(void) {
    WNDCLASSA wc = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sendwait: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "sendwait";
    RegisterClassA(&wc);
    win = make();
    waits(QS_SENDMESSAGE);
    waits(QS_SENDMESSAGE | QS_POSTMESSAGE);
    unblock();
    paints();
    DestroyWindow(win);
    put("sendwait: done\r\n");
    ExitProcess(42);
}
