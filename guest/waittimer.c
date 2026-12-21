/*
 * 待機可能タイマの縦断シナリオ (kernel32 の CreateWaitableTimerA・SetWaitableTimer・CancelWaitableTimer・
 * WaitForSingleObjectEx)。古い体験版は、相対の期限 (100 ナノ秒単位の負の数) で手動のタイマを設定し、
 * 警告可能な WaitForSingleObjectEx で待って一コマの時間を刻む。
 *
 * - create_*: 名前の無いタイマを作った答えが NULL か、最後のエラー (前に 1234 にする)。
 * - fresh_wait0: 作ったばかりのタイマを 0 ミリ秒で待つ。
 * - set_*: SetWaitableTimer の答えと最後のエラー。wait_*: その後に待った答えと最後のエラー。
 * - cancel_*: CancelWaitableTimer の答えと最後のエラー、その後に待った答え。
 * - auto_*: 自動のタイマ。set_event・cancel_event・set_null・cancel_null: タイマでないハンドル。
 * - ex_*: WaitForSingleObjectEx (警告可能と、そうでない待ち)。close_*: CloseHandle。
 *
 * 待った長さは書かない (実行のたびに変わる)。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と
 * 終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI CreateWaitableTimerA(LPVOID security, BOOL manual, LPCSTR name);
IMPORT BOOL WINAPI SetWaitableTimer(HANDLE timer, const LONGLONG *due, LONG period, LPVOID routine, LPVOID argument, BOOL resume);
IMPORT BOOL WINAPI CancelWaitableTimer(HANDLE timer);
IMPORT DWORD WINAPI WaitForSingleObjectEx(HANDLE handle, DWORD milliseconds, BOOL alertable);
IMPORT BOOL WINAPI SetEvent(HANDLE event);

#define MARK 1234u
/* 1 ミリ秒、0.5 ミリ秒、10 秒の相対の期限 (100 ナノ秒単位)。 */
#define ONE_MS (-10000LL)
#define HALF_MS (-5000LL)
#define TEN_S (-100000000LL)

static void row(const char *name, DWORD value, DWORD error) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void set(const char *name, HANDLE timer, LONGLONG due) {
    BOOL ok;
    SetLastError(MARK);
    ok = SetWaitableTimer(timer, &due, 0, NULL, NULL, FALSE);
    row(name, (DWORD)ok, GetLastError());
}

static void wait(const char *name, HANDLE handle, DWORD millis) {
    DWORD got;
    SetLastError(MARK);
    got = WaitForSingleObject(handle, millis);
    row(name, got, GetLastError());
}

static void wait_ex(const char *name, HANDLE handle, DWORD millis, BOOL alertable) {
    DWORD got;
    SetLastError(MARK);
    got = WaitForSingleObjectEx(handle, millis, alertable);
    row(name, got, GetLastError());
}

static void cancel(const char *name, HANDLE handle) {
    BOOL ok;
    SetLastError(MARK);
    ok = CancelWaitableTimer(handle);
    row(name, (DWORD)ok, GetLastError());
}

static void close(const char *name, HANDLE handle) {
    BOOL ok;
    SetLastError(MARK);
    ok = CloseHandle(handle);
    row(name, (DWORD)ok, GetLastError());
}

void entry(void) {
    HANDLE manual, automatic, event;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("waittimer: start\r\n");
    SetLastError(MARK);
    manual = CreateWaitableTimerA(NULL, TRUE, NULL);
    row("create_manual", manual == NULL, GetLastError());
    wait("fresh_wait0", manual, 0);
    set("set_1ms", manual, ONE_MS);
    wait("wait_infinite", manual, INFINITE);
    wait("wait_again", manual, 0);
    set("set_10s", manual, TEN_S);
    wait("reset_wait0", manual, 0);
    wait_ex("ex_alertable_10", manual, 10, TRUE);
    cancel("cancel_armed", manual);
    cancel("cancel_again", manual);
    wait("cancel_wait0", manual, 0);
    set("set_zero", manual, 0);
    wait("zero_wait", manual, 1000);
    set("set_half", manual, HALF_MS);
    wait_ex("ex_alertable_half", manual, 1000, TRUE);
    cancel("cancel_signaled", manual);
    wait("signaled_after_cancel", manual, 0);

    SetLastError(MARK);
    automatic = CreateWaitableTimerA(NULL, FALSE, NULL);
    row("create_auto", automatic == NULL, GetLastError());
    set("auto_set_1ms", automatic, ONE_MS);
    wait_ex("auto_ex_plain", automatic, INFINITE, FALSE);
    wait("auto_wait0", automatic, 0);
    set("auto_set_10s", automatic, TEN_S);
    set("auto_set_replace", automatic, ONE_MS);
    wait("auto_replaced", automatic, INFINITE);

    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    set("set_event", event, ONE_MS);
    cancel("cancel_event", event);
    set("set_null", NULL, ONE_MS);
    cancel("cancel_null", NULL);
    wait_ex("ex_event_unset", event, 0, TRUE);
    SetEvent(event);
    wait_ex("ex_event_set", event, 0, TRUE);
    wait_ex("ex_null", NULL, 0, TRUE);

    close("close_manual", manual);
    close("close_auto", automatic);
    close("close_event", event);
    set("set_closed", manual, ONE_MS);
    cancel("cancel_closed", manual);
    close("close_again", manual);
    put("waittimer: end\r\n");
    ExitProcess(42);
}
