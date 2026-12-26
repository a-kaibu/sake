/*
 * MsgWaitForMultipleObjectsEx のゲスト (user32)。旗 MWMO_WAITALL・MWMO_ALERTABLE・MWMO_INPUTAVAILABLE と、知らない旗の
 * 答えを確かめる。
 *
 * - post.*・paint.*・timer.*: 覗いた後や GetQueueStatus の後に残る入力を、MWMO_INPUTAVAILABLE が数えるか。
 * - event.*・all.*: シグナルの対象との順と、全てを待つとき。
 * - sent.*: 別のスレッドが SendMessageA している間。
 * - apc.*: 積んだ非同期の手続き (QueueUserAPC) と MWMO_ALERTABLE。
 * 各行は答えと、前に 1234 にした最後のエラー。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT DWORD WINAPI MsgWaitForMultipleObjectsEx(DWORD count, const HANDLE *handles, DWORD millis, DWORD mask, DWORD flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI ValidateRect(HWND hwnd, const RECT *rect);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT DWORD WINAPI QueueUserAPC(void *function, HANDLE thread, DWORD data);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT DWORD WINAPI GetQueueStatus(UINT flags);
IMPORT BOOL WINAPI DuplicateHandle(HANDLE source_process, HANDLE source, HANDLE target_process, HANDLE *target, DWORD access, BOOL inherit, DWORD options);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT void WINAPI Sleep(DWORD ms);

#define MARK 1234u
#define WM_APP 0x8000u
#define QS_KEY 0x0001u
#define QS_POSTMESSAGE 0x0008u
#define QS_ALLINPUT 0x04FFu
/* Inno Setup の起動役の待つ種類 (QS_ALLINPUT から QS_ALLPOSTMESSAGE と QS_RAWINPUT を除いたもの)。 */
#define QS_INNO 0x00FFu

static HWND win;
static DWORD seen;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_APP || msg == WM_APP + 1 || msg == WM_TIMER) {
        put("proc.");
        put_hex(seen++);
        put("=");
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


#define MWMO_WAITALL 1u
#define MWMO_ALERTABLE 2u
#define MWMO_INPUTAVAILABLE 4u

static void wait(const char *name, DWORD count, const HANDLE *handles, DWORD millis, DWORD mask, DWORD flags) {
    DWORD got;
    SetLastError(MARK);
    got = MsgWaitForMultipleObjectsEx(count, handles, millis, mask, flags);
    row(name, got);
}

static void drain(void) {
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&m);
    }
}

static DWORD WINAPI sender(LPVOID parameter) {
    SetEvent((HANDLE)parameter);
    return (DWORD)SendMessageA(win, WM_APP + 1, 5, 0);
}

static void WINAPI called(DWORD data) {
    put("apc=");
    put_hex(data);
    put("\r\n");
}

static HANDLE main_thread;

/* 100 ミリ秒の後に、呼んだスレッドへ手続きを積むか、メッセージを投函するか、イベントを立てる。 */
static DWORD WINAPI later(LPVOID parameter) {
    Sleep(100);
    if (parameter == NULL) {
        QueueUserAPC((void *)called, main_thread, 4);
    } else {
        SetEvent((HANDLE)parameter);
    }
    return 0;
}

void entry(void) {
    WNDCLASSA wc = {0};
    HANDLE event, thread, ready;
    HANDLE none = NULL;
    MSG m;
    DWORD id;
    BOOL got;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("msgwaitex: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "msgwaitex";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "msgwaitex", "msgwaitex", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    drain();

    wait("empty", 0, NULL, 0, QS_ALLINPUT, 0);
    wait("empty.available", 0, NULL, 10, QS_ALLINPUT, MWMO_INPUTAVAILABLE);

    PostMessageA(win, WM_APP, 1, 0);
    wait("post.new", 0, NULL, 0, QS_ALLINPUT, 0);
    wait("post.again", 0, NULL, 0, QS_ALLINPUT, 0);
    wait("post.available", 0, NULL, 0, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    wait("post.available.again", 0, NULL, 0, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    wait("post.available.key", 0, NULL, 0, QS_KEY, MWMO_INPUTAVAILABLE);
    PeekMessageA(&m, NULL, 0, 0, PM_NOREMOVE);
    wait("post.peeked", 0, NULL, 0, QS_ALLINPUT, 0);
    wait("post.peeked.available", 0, NULL, 0, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    line("post.status", GetQueueStatus(QS_ALLINPUT));
    wait("post.status.available", 0, NULL, 0, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    drain();
    wait("post.drained", 0, NULL, 0, QS_ALLINPUT, MWMO_INPUTAVAILABLE);

    InvalidateRect(win, NULL, TRUE);
    ShowWindow(win, 4);
    PeekMessageA(&m, NULL, 0, 0, PM_NOREMOVE);
    wait("paint.peeked", 0, NULL, 0, 0x20u, 0);
    wait("paint.available", 0, NULL, 0, 0x20u, MWMO_INPUTAVAILABLE);
    ValidateRect(win, NULL);
    wait("paint.valid", 0, NULL, 0, 0x20u, MWMO_INPUTAVAILABLE);
    ShowWindow(win, 0);
    drain();

    SetTimer(win, 9, 10, NULL);
    Sleep(50);
    PeekMessageA(&m, NULL, 0x600, 0x601, 0);
    wait("timer.peeked", 0, NULL, 0, 0x10u, 0);
    wait("timer.available", 0, NULL, 0, 0x10u, MWMO_INPUTAVAILABLE);
    KillTimer(win, 9);
    wait("timer.killed", 0, NULL, 0, 0x10u, 0);
    wait("timer.killed.available", 0, NULL, 0, 0x10u, MWMO_INPUTAVAILABLE);
    line("timer.killed.status", GetQueueStatus(0x10u));
    wait("timer.asked.available", 0, NULL, 0, 0x10u, MWMO_INPUTAVAILABLE);
    drain();
    wait("timer.drained.available", 0, NULL, 0, 0x10u, MWMO_INPUTAVAILABLE);

    event = CreateEventA(NULL, TRUE, TRUE, NULL);
    PostMessageA(win, WM_APP, 3, 0);
    wait("event.both", 1, &event, 0, QS_ALLINPUT, 0);
    wait("event.seen.available", 1, &event, 0, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    ResetEvent(event);
    wait("event.off.available", 1, &event, 0, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    drain();
    SetEvent(event);
    wait("all.signal", 1, &event, 0, QS_ALLINPUT, MWMO_WAITALL);
    PostMessageA(win, WM_APP, 4, 0);
    wait("all.both", 1, &event, 0, QS_ALLINPUT, MWMO_WAITALL);
    wait("all.seen", 1, &event, 0, QS_ALLINPUT, MWMO_WAITALL);
    wait("all.seen.available", 1, &event, 0, QS_ALLINPUT, MWMO_WAITALL | MWMO_INPUTAVAILABLE);
    ResetEvent(event);
    wait("all.off.available", 1, &event, 0, QS_ALLINPUT, MWMO_WAITALL | MWMO_INPUTAVAILABLE);
    drain();

    /* 全てを待って期限の切れた上の呼び出しが残した列の合図を、ここで取る (残すと、次の待ちがスレッドの終わりと競う)。 */
    wait("sent.stale", 0, NULL, 0, QS_ALLINPUT, 0);
    wait("sent.stale.again", 0, NULL, 0, QS_ALLINPUT, 0);

    ready = CreateEventA(NULL, TRUE, FALSE, NULL);
    thread = CreateThread(NULL, 0, sender, ready, 0, &id);
    WaitForSingleObject(ready, 5000);
    Sleep(200);
    wait("sent.first", 1, &thread, 0, QS_ALLINPUT, 0);
    wait("sent.again", 1, &thread, 0, QS_ALLINPUT, 0);
    wait("sent.available", 1, &thread, 0, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    line("sent.status", GetQueueStatus(QS_ALLINPUT));
    wait("sent.status.available", 1, &thread, 0, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    SetLastError(MARK);
    got = PeekMessageA(&m, NULL, 0, 0, PM_REMOVE);
    row("sent.peek", (DWORD)got);
    wait("sent.exit", 1, &thread, 5000, QS_ALLINPUT, 0);
    CloseHandle(thread);
    CloseHandle(ready);
    drain();

    ResetEvent(event);
    QueueUserAPC((void *)called, GetCurrentThread(), 1);
    wait("apc.deaf", 1, &event, 0, QS_ALLINPUT, 0);
    wait("apc.alertable", 1, &event, 1000, QS_ALLINPUT, MWMO_ALERTABLE);
    wait("apc.done", 1, &event, 0, QS_ALLINPUT, MWMO_ALERTABLE);
    QueueUserAPC((void *)called, GetCurrentThread(), 2);
    PostMessageA(win, WM_APP, 5, 0);
    wait("apc.message", 1, &event, 0, QS_ALLINPUT, MWMO_ALERTABLE);
    wait("apc.after", 1, &event, 0, QS_ALLINPUT, MWMO_ALERTABLE);
    drain();
    QueueUserAPC((void *)called, GetCurrentThread(), 3);
    SetEvent(event);
    wait("apc.signal", 1, &event, 0, QS_ALLINPUT, MWMO_ALERTABLE);
    wait("apc.signal.after", 1, &event, 0, QS_ALLINPUT, MWMO_ALERTABLE);
    drain();

    wait("flags.8", 0, NULL, 0, QS_ALLINPUT, 8);
    wait("flags.high", 1, &event, 0, QS_ALLINPUT, 0x80000000u);
    wait("all.none", 0, NULL, 0, QS_ALLINPUT, MWMO_WAITALL);

    for (id = 0; id < 32; id++) {
        put("bit ");
        put_hex(1u << id);
        wait("", 0, NULL, 0, QS_ALLINPUT, 1u << id);
    }

    drain();
    SetEvent(event);
    PostMessageA(win, WM_APP, 7, 0);
    PeekMessageA(&m, NULL, 0, 0, PM_NOREMOVE);
    wait("all.peeked", 1, &event, 0, QS_ALLINPUT, MWMO_WAITALL);
    wait("all.peeked.available", 1, &event, 0, QS_ALLINPUT, MWMO_WAITALL | MWMO_INPUTAVAILABLE);
    wait("all.peeked.again", 1, &event, 0, QS_ALLINPUT, MWMO_WAITALL);
    wait("posted.kind.available", 0, NULL, 0, 0x100u, MWMO_INPUTAVAILABLE);
    drain();

    ResetEvent(event);
    QueueUserAPC((void *)called, GetCurrentThread(), 5);
    wait("apc.all", 1, &event, 1000, QS_ALLINPUT, MWMO_WAITALL | MWMO_ALERTABLE);
    DuplicateHandle(GetCurrentProcess(), GetCurrentThread(), GetCurrentProcess(), &main_thread, 0, FALSE, 2);
    thread = CreateThread(NULL, 0, later, NULL, 0, &id);
    wait("apc.blocked", 1, &event, 5000, QS_ALLINPUT, MWMO_ALERTABLE);
    WaitForSingleObject(thread, 5000);
    CloseHandle(thread);
    thread = CreateThread(NULL, 0, later, event, 0, &id);
    wait("apc.object", 1, &event, 5000, QS_ALLINPUT, MWMO_ALERTABLE);
    WaitForSingleObject(thread, 5000);
    CloseHandle(thread);
    CloseHandle(main_thread);
    wait("null.one", 1, &none, 0, QS_ALLINPUT, 0);
    CloseHandle(event);
    put("msgwaitex: done\r\n");
    ExitProcess(42);
}
