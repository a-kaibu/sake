/*
 * MsgWaitForMultipleObjects のゲスト (user32)。Inno Setup の起動役 (体験版 c02c) は子のプロセスを起こした後、
 * PeekMessageA で列を空にしては MsgWaitForMultipleObjects(1, &process, FALSE, INFINITE, QS_ALLINPUT) で
 * 子の終わりか新しい入力を待つ。どの入力を「新しい」とみなすかを確かめる。
 *
 * - empty.*: 列が空のときの答え (0 ミリ秒と 10 ミリ秒)。
 * - post.*: 投函した直後 (new)、覗かずにもう一度 (again)、QS_KEY だけの選び方 (keyonly)、PM_NOREMOVE で覗いた後
 *   (peeked)、取り出した後 (drained)。
 * - event.*: シグナルのイベントと新しい投函 (both)、シグナルでないイベントと新しい投函 (message)。
 * - all.*: fWaitAll が TRUE のとき (シグナルだけ、シグナルと投函、投函だけ)。
 * - event.only: シグナルのイベントだけ。
 * - sent.*: 別のスレッドが SendMessageA している間 (first)、覗かずにもう一度 (again)、QS_POSTMESSAGE だけの選び方
 *   (postonly)、送られた手続きを処理する PeekMessageA の答え (peek)、スレッドの終わり (exit)。
 * - timer.*: SetTimer の後の待ちと、その後に取り出したメッセージ。
 * - ff.*: Inno Setup の起動役の待つ種類 0xFF で、空・投函・覗いた後・タイマ。
 * - null.*: NULL のハンドル。
 * - proc.N: ウィンドウの手続きが受けたメッセージ。
 * 各行は答えと、前に 1234 にした最後のエラー。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT DWORD WINAPI MsgWaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD millis, DWORD mask);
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

static void wait(const char *name, DWORD count, const HANDLE *handles, BOOL all, DWORD millis, DWORD mask) {
    DWORD got;
    SetLastError(MARK);
    got = MsgWaitForMultipleObjects(count, handles, all, millis, mask);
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

void entry(void) {
    WNDCLASSA wc = {0};
    HANDLE event, thread, ready;
    HANDLE none = NULL;
    MSG m;
    DWORD id;
    BOOL got;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("msgwait: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "msgwait";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "msgwait", "msgwait", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    drain();

    wait("empty.0", 0, NULL, FALSE, 0, QS_ALLINPUT);
    wait("empty.10", 0, NULL, FALSE, 10, QS_ALLINPUT);

    PostMessageA(win, WM_APP, 1, 0);
    wait("post.new", 0, NULL, FALSE, 0, QS_ALLINPUT);
    wait("post.again", 0, NULL, FALSE, 0, QS_ALLINPUT);
    PostMessageA(win, WM_APP, 2, 0);
    wait("post.keyonly", 0, NULL, FALSE, 0, QS_KEY);
    PeekMessageA(&m, NULL, 0, 0, PM_NOREMOVE);
    wait("post.peeked", 0, NULL, FALSE, 0, QS_ALLINPUT);
    drain();
    wait("post.drained", 0, NULL, FALSE, 0, QS_ALLINPUT);

    event = CreateEventA(NULL, TRUE, TRUE, NULL);
    PostMessageA(win, WM_APP, 3, 0);
    wait("event.both", 1, &event, FALSE, 0, QS_ALLINPUT);
    ResetEvent(event);
    wait("event.message", 1, &event, FALSE, 0, QS_ALLINPUT);
    drain();
    wait("event.none", 1, &event, FALSE, 0, QS_ALLINPUT);
    SetEvent(event);
    wait("event.only", 1, &event, FALSE, 0, QS_ALLINPUT);
    ResetEvent(event);

    SetEvent(event);
    wait("all.signal", 1, &event, TRUE, 0, QS_ALLINPUT);
    PostMessageA(win, WM_APP, 4, 0);
    wait("all.both", 1, &event, TRUE, 0, QS_ALLINPUT);
    drain();
    ResetEvent(event);
    PostMessageA(win, WM_APP, 5, 0);
    wait("all.message", 1, &event, TRUE, 0, QS_ALLINPUT);
    drain();

    ready = CreateEventA(NULL, TRUE, FALSE, NULL);
    thread = CreateThread(NULL, 0, sender, ready, 0, &id);
    WaitForSingleObject(ready, 5000);
    Sleep(200);
    wait("sent.first", 1, &thread, FALSE, 0, QS_ALLINPUT);
    wait("sent.again", 1, &thread, FALSE, 0, QS_ALLINPUT);
    wait("sent.postonly", 1, &thread, FALSE, 0, QS_POSTMESSAGE);
    SetLastError(MARK);
    got = PeekMessageA(&m, NULL, 0, 0, PM_REMOVE);
    row("sent.peek", (DWORD)got);
    wait("sent.exit", 1, &thread, FALSE, 5000, QS_ALLINPUT);
    CloseHandle(thread);
    CloseHandle(ready);

    SetTimer(win, 9, 10, NULL);
    wait("timer.fire", 0, NULL, FALSE, 5000, QS_ALLINPUT);
    SetLastError(MARK);
    got = PeekMessageA(&m, NULL, 0, 0, PM_REMOVE);
    row("timer.peek", (DWORD)got);
    line("timer.message", m.message);
    DispatchMessageA(&m);
    KillTimer(win, 9);
    drain();

    wait("ff.empty", 0, NULL, FALSE, 0, QS_INNO);
    PostMessageA(win, WM_APP, 6, 0);
    wait("ff.post", 0, NULL, FALSE, 0, QS_INNO);
    PeekMessageA(&m, NULL, 0, 0, PM_NOREMOVE);
    wait("ff.peeked", 0, NULL, FALSE, 0, QS_INNO);
    drain();
    SetTimer(win, 10, 10, NULL);
    wait("ff.timer", 0, NULL, FALSE, 5000, QS_INNO);
    KillTimer(win, 10);
    drain();

    wait("null.one", 1, &none, FALSE, 0, QS_ALLINPUT);
    CloseHandle(event);
    put("msgwait: done\r\n");
    ExitProcess(42);
}
