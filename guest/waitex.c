/*
 * 警告可能な待ちと APC の縦断シナリオ (kernel32 の QueueUserAPC・SleepEx・WaitForSingleObjectEx・WaitForMultipleObjectsEx・
 * SignalObjectAndWait・SetWaitableTimer の完了の手続きと周期・SetWaitableTimerEx・PulseEvent)。
 *
 * - queue: APC を積んで警告可能に待ったときの、呼ばれる順と答え。警告可能でない待ちは呼ばない。
 * - signaled: 待つ物が既に合図しているときの APC との順。
 * - nested: 手続きの中で積んだ APC と、手続きの中の警告可能な待ち。
 * - other: 他のスレッドに積む・始まる前のスレッド・終わったスレッド・違うハンドル。
 * - joined: SignalObjectAndWait の合図する物と待つ物の種類ごと。
 * - pulse: 待っているスレッドの数ごとの PulseEvent。
 * - timer: 完了の手続きと引数、周期、取り消し、期限の許し。
 *
 * calls は呼ばれた手続きの引数の並び。時刻には依らない書き方にする。
 */
#include "out.h"

typedef void(WINAPI *APC)(DWORD parameter);
typedef void(WINAPI *TIMED)(LPVOID argument, DWORD low, DWORD high);
typedef struct {
    DWORD version;
    DWORD flags;
    LPCSTR reason;
} REASON;

IMPORT DWORD WINAPI QueueUserAPC(APC routine, HANDLE thread, DWORD parameter);
IMPORT DWORD WINAPI SleepEx(DWORD milliseconds, BOOL alertable);
IMPORT DWORD WINAPI WaitForSingleObjectEx(HANDLE handle, DWORD milliseconds, BOOL alertable);
IMPORT DWORD WINAPI WaitForMultipleObjectsEx(DWORD count, const HANDLE *handles, BOOL all, DWORD milliseconds, BOOL alertable);
IMPORT DWORD WINAPI SignalObjectAndWait(HANDLE signal, HANDLE wait, DWORD milliseconds, BOOL alertable);
IMPORT HANDLE WINAPI CreateMutexA(LPVOID security, BOOL owner, LPCSTR name);
IMPORT BOOL WINAPI ReleaseMutex(HANDLE mutex);
IMPORT HANDLE WINAPI CreateSemaphoreA(LPVOID security, LONG initial, LONG maximum, LPCSTR name);
IMPORT BOOL WINAPI ReleaseSemaphore(HANDLE semaphore, LONG count, LONG *previous);
IMPORT BOOL WINAPI PulseEvent(HANDLE event);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT HANDLE WINAPI CreateWaitableTimerA(LPVOID security, BOOL manual, LPCSTR name);
IMPORT BOOL WINAPI SetWaitableTimer(HANDLE timer, const LONGLONG *due, LONG period, TIMED routine, LPVOID argument, BOOL resume);
IMPORT BOOL WINAPI SetWaitableTimerEx(HANDLE timer, const LONGLONG *due, LONG period, TIMED routine, LPVOID argument, const REASON *reason, DWORD tolerable);
IMPORT BOOL WINAPI CancelWaitableTimer(HANDLE timer);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);
IMPORT HANDLE WINAPI OpenThread(DWORD access, BOOL inherit, DWORD id);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define MARK 1234u

static char calls[64];
static DWORD called;
static HANDLE event_auto;
static HANDLE event_manual;

static void note(char what) {
    if (called < sizeof calls - 1) {
        calls[called++] = what;
        calls[called] = 0;
    }
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void row(const char *name, DWORD result) {
    DWORD error = GetLastError();
    put(name);
    put_value(" result", result);
    put_value(" error", error);
    put(" calls=[");
    put(calls);
    put("]\r\n");
    called = 0;
    calls[0] = 0;
    SetLastError(MARK);
}

static void WINAPI plain(DWORD parameter) {
    note((char)parameter);
}

static void WINAPI failing(DWORD parameter) {
    note((char)parameter);
    SetLastError(77);
}

static void WINAPI requeue(DWORD parameter) {
    note((char)parameter);
    if (parameter < 'd') {
        QueueUserAPC(requeue, GetCurrentThread(), parameter + 1);
    }
}

static void WINAPI inner_wait(DWORD parameter) {
    DWORD result;
    note((char)parameter);
    result = SleepEx(0, TRUE);
    note(result == 0 ? '0' : result == 0xC0 ? 'I' : '?');
    note((char)(parameter - 'a' + 'A'));
}

static void WINAPI setter(DWORD parameter) {
    note((char)parameter);
    SetEvent(event_auto);
}

static void queue(void) {
    HANDLE both[2];
    HANDLE self = GetCurrentThread();
    both[0] = event_auto;
    both[1] = event_manual;
    SetLastError(MARK);
    row("queue answer", QueueUserAPC(plain, self, 'a'));
    row("queue plain wait", WaitForSingleObject(event_auto, 0));
    row("queue sleep plain", SleepEx(0, FALSE));
    row("queue sleep zero", SleepEx(0, TRUE));
    row("queue sleep empty", SleepEx(0, TRUE));
    QueueUserAPC(plain, self, 'a');
    QueueUserAPC(plain, self, 'b');
    QueueUserAPC(plain, self, 'c');
    row("queue three", SleepEx(1000, TRUE));
    QueueUserAPC(plain, self, 'a');
    row("queue infinite", SleepEx(INFINITE, TRUE));
    QueueUserAPC(failing, self, 'a');
    row("queue error", SleepEx(0, TRUE));
    QueueUserAPC(plain, self, 'a');
    row("queue single", WaitForSingleObjectEx(event_auto, 1000, TRUE));
    QueueUserAPC(plain, self, 'a');
    row("queue single zero", WaitForSingleObjectEx(event_auto, 0, TRUE));
    row("queue single empty", WaitForSingleObjectEx(event_auto, 0, TRUE));
    QueueUserAPC(plain, self, 'a');
    row("queue any", WaitForMultipleObjectsEx(2, both, FALSE, 1000, TRUE));
    QueueUserAPC(plain, self, 'a');
    row("queue all", WaitForMultipleObjectsEx(2, both, TRUE, 1000, TRUE));
    QueueUserAPC(plain, self, 'a');
    row("queue any plain", WaitForMultipleObjectsEx(2, both, FALSE, 0, FALSE));
    row("queue any later", WaitForMultipleObjectsEx(2, both, FALSE, 0, TRUE));
    QueueUserAPC(plain, self, 'a');
    row("queue bad handle", WaitForSingleObjectEx(NULL, 0, TRUE));
    row("queue bad count", WaitForMultipleObjectsEx(0, both, FALSE, 0, TRUE));
    row("queue drained", SleepEx(0, TRUE));
    QueueUserAPC(setter, self, 'a');
    row("queue setter", WaitForSingleObjectEx(event_auto, 1000, TRUE));
    row("queue after setter", WaitForSingleObjectEx(event_auto, 0, TRUE));
}

static void signaled(void) {
    HANDLE both[2];
    HANDLE self = GetCurrentThread();
    both[0] = event_auto;
    both[1] = event_manual;
    SetEvent(event_auto);
    QueueUserAPC(plain, self, 'a');
    row("signaled single", WaitForSingleObjectEx(event_auto, 1000, TRUE));
    row("signaled single left", WaitForSingleObjectEx(event_auto, 0, TRUE));
    row("signaled single last", SleepEx(0, TRUE));
    SetEvent(event_auto);
    QueueUserAPC(plain, self, 'a');
    row("signaled any", WaitForMultipleObjectsEx(2, both, FALSE, 1000, TRUE));
    row("signaled any left", WaitForMultipleObjectsEx(2, both, FALSE, 0, TRUE));
    row("signaled any last", SleepEx(0, TRUE));
    SetEvent(event_auto);
    SetEvent(event_manual);
    QueueUserAPC(plain, self, 'a');
    row("signaled all", WaitForMultipleObjectsEx(2, both, TRUE, 1000, TRUE));
    row("signaled all left", WaitForMultipleObjectsEx(2, both, TRUE, 0, TRUE));
    row("signaled all last", SleepEx(0, TRUE));
    ResetEvent(event_manual);
    ResetEvent(event_auto);
}

static void nested(void) {
    HANDLE self = GetCurrentThread();
    QueueUserAPC(requeue, self, 'a');
    row("nested requeue", SleepEx(0, TRUE));
    row("nested requeue left", SleepEx(0, TRUE));
    QueueUserAPC(inner_wait, self, 'a');
    QueueUserAPC(inner_wait, self, 'b');
    QueueUserAPC(plain, self, 'c');
    row("nested wait", SleepEx(0, TRUE));
    row("nested wait left", SleepEx(0, TRUE));
}

static DWORD WINAPI sleeper(LPVOID parameter) {
    DWORD result;
    SetEvent(event_manual);
    result = SleepEx(INFINITE, TRUE);
    note(result == 0xC0 ? 'I' : '?');
    (void)parameter;
    return 5;
}

static DWORD WINAPI starter(LPVOID parameter) {
    note('s');
    note(SleepEx(0, TRUE) == 0 ? '0' : 'I');
    (void)parameter;
    return 6;
}

static void other(void) {
    HANDLE thread = CreateThread(NULL, 0, sleeper, NULL, 0, NULL);
    HANDLE limited;
    DWORD id;
    WaitForSingleObject(event_manual, INFINITE);
    SetLastError(MARK);
    row("other queue", QueueUserAPC(plain, thread, 'a'));
    row("other joined", WaitForSingleObject(thread, INFINITE));
    row("other ended", QueueUserAPC(plain, thread, 'a'));
    CloseHandle(thread);
    ResetEvent(event_manual);
    thread = CreateThread(NULL, 0, starter, NULL, 4, &id);
    SetLastError(MARK);
    row("other suspended", QueueUserAPC(plain, thread, 'a'));
    limited = OpenThread(0x10, FALSE, id);
    SetLastError(MARK);
    row("other set context", QueueUserAPC(plain, limited, 'b'));
    CloseHandle(limited);
    limited = OpenThread(0x1FFFFF & ~0x10u, FALSE, id);
    SetLastError(MARK);
    row("other no set context", QueueUserAPC(plain, limited, 'c'));
    CloseHandle(limited);
    ResumeThread(thread);
    SetLastError(MARK);
    row("other resumed", WaitForSingleObject(thread, INFINITE));
    CloseHandle(thread);
    SetLastError(MARK);
    row("other null", QueueUserAPC(plain, NULL, 'a'));
    row("other event", QueueUserAPC(plain, event_auto, 'a'));
}

static HANDLE held;

static DWORD WINAPI owner(LPVOID parameter) {
    note((char)('0' + WaitForSingleObject(held, INFINITE)));
    ReleaseMutex(held);
    (void)parameter;
    return 7;
}

static void joined(void) {
    HANDLE mutex = CreateMutexA(NULL, TRUE, NULL);
    HANDLE semaphore = CreateSemaphoreA(NULL, 0, 1, NULL);
    HANDLE thread;
    SetLastError(MARK);
    row("joined event event", SignalObjectAndWait(event_auto, event_manual, 0, FALSE));
    row("joined event left", WaitForSingleObject(event_auto, 0));
    row("joined same", SignalObjectAndWait(event_auto, event_auto, 0, FALSE));
    row("joined semaphore", SignalObjectAndWait(semaphore, semaphore, 0, FALSE));
    SignalObjectAndWait(semaphore, event_auto, 0, FALSE);
    SetLastError(MARK);
    row("joined semaphore full", SignalObjectAndWait(semaphore, event_auto, 0, FALSE));
    row("joined mutex", SignalObjectAndWait(mutex, event_auto, 0, FALSE));
    row("joined mutex not owned", SignalObjectAndWait(mutex, event_auto, 0, FALSE));
    row("joined thread", SignalObjectAndWait(GetCurrentThread(), event_auto, 0, FALSE));
    row("joined null", SignalObjectAndWait(NULL, event_auto, 0, FALSE));
    row("joined wait null", SignalObjectAndWait(event_auto, NULL, 0, FALSE));
    row("joined wait null left", WaitForSingleObject(event_auto, 0));
    row("joined wait self", SignalObjectAndWait(event_auto, GetCurrentThread(), 0, FALSE));
    row("joined wait self left", WaitForSingleObject(event_auto, 0));
    QueueUserAPC(plain, GetCurrentThread(), 'a');
    row("joined alertable", SignalObjectAndWait(event_auto, event_manual, 1000, TRUE));
    row("joined alertable left", WaitForSingleObject(event_auto, 0));
    QueueUserAPC(plain, GetCurrentThread(), 'a');
    row("joined not alertable", SignalObjectAndWait(event_auto, event_manual, 0, FALSE));
    row("joined drained", SleepEx(0, TRUE));
    ResetEvent(event_auto);
    WaitForSingleObject(mutex, 0);
    held = mutex;
    thread = CreateThread(NULL, 0, owner, NULL, 0, NULL);
    SetLastError(MARK);
    row("joined handed", SignalObjectAndWait(mutex, thread, INFINITE, FALSE));
    CloseHandle(thread);
    CloseHandle(mutex);
    CloseHandle(semaphore);
}

static HANDLE gate;
static HANDLE ready;

static DWORD WINAPI waiter(LPVOID parameter) {
    (void)parameter;
    ReleaseSemaphore(ready, 1, NULL);
    if (WaitForSingleObject(gate, 3000) == 0) {
        ReleaseSemaphore(ready, 1, NULL);
        return 1;
    }
    return 0;
}

/* 三つのスレッドが待っているイベントを一度だけ鳴らす。 */
static void pulse(BOOL manual, BOOL initial) {
    HANDLE threads[3];
    DWORD i;
    DWORD sum = 0;
    gate = CreateEventA(NULL, manual, initial, NULL);
    ready = CreateSemaphoreA(NULL, 0, 9, NULL);
    SetLastError(MARK);
    put_value("pulse manual", (DWORD)manual);
    put_value(" initial", (DWORD)initial);
    row("", (DWORD)PulseEvent(gate));
    row("pulse left", WaitForSingleObject(gate, 0));
    for (i = 0; i < 3; i++) {
        threads[i] = CreateThread(NULL, 0, waiter, NULL, 0, NULL);
        WaitForSingleObject(ready, INFINITE);
    }
    Sleep(300);
    SetLastError(MARK);
    row("pulse waiters", (DWORD)PulseEvent(gate));
    WaitForMultipleObjectsEx(3, threads, TRUE, INFINITE, FALSE);
    for (i = 0; i < 3; i++) {
        DWORD code = 9;
        GetExitCodeThread(threads[i], &code);
        sum += code;
        CloseHandle(threads[i]);
    }
    line("pulse woke", sum);
    SetLastError(MARK);
    row("pulse after", WaitForSingleObject(gate, 0));
    CloseHandle(gate);
    CloseHandle(ready);
}

static unsigned long long seen;

static void WINAPI timed(LPVOID argument, DWORD low, DWORD high) {
    unsigned long long now;
    unsigned long long given = ((unsigned long long)high << 32) | low;
    note((char)(DWORD)argument);
    GetSystemTimeAsFileTime(&now);
    /* 渡る時刻は、期限から呼ばれた時までの間。 */
    note(given <= now && now - given < 50000000ull ? '+' : '-');
    note(given >= seen ? '+' : '-');
    seen = given;
}

static void timers(void) {
    HANDLE timer = CreateWaitableTimerA(NULL, FALSE, NULL);
    HANDLE manual = CreateWaitableTimerA(NULL, TRUE, NULL);
    REASON reason;
    LONGLONG due = 0;
    DWORD i;
    reason.version = 0;
    reason.flags = 1;
    reason.reason = "sake";
    SetLastError(MARK);
    row("timer routine set", (DWORD)SetWaitableTimer(timer, &due, 0, timed, (LPVOID)'a', FALSE));
    row("timer routine", SleepEx(1000, TRUE));
    row("timer routine once", SleepEx(50, TRUE));
    row("timer signaled", WaitForSingleObject(timer, 0));
    due = -10000;
    SetWaitableTimer(timer, &due, 0, timed, (LPVOID)'b', FALSE);
    Sleep(100);
    SetLastError(MARK);
    row("timer missed", WaitForSingleObjectEx(timer, 0, TRUE));
    row("timer missed next", WaitForSingleObjectEx(timer, 0, TRUE));
    SetWaitableTimer(timer, &due, 0, timed, (LPVOID)'c', FALSE);
    Sleep(100);
    CancelWaitableTimer(timer);
    SetLastError(MARK);
    row("timer canceled after", SleepEx(0, TRUE));
    SetWaitableTimer(timer, &due, 0, timed, (LPVOID)'d', FALSE);
    Sleep(100);
    SetWaitableTimer(timer, &due, 0, timed, (LPVOID)'e', FALSE);
    Sleep(100);
    SetLastError(MARK);
    row("timer replaced", SleepEx(0, TRUE));
    row("timer replaced next", SleepEx(0, TRUE));
    /* 周期。 */
    row("timer period set", (DWORD)SetWaitableTimer(timer, &due, 20, timed, (LPVOID)'p', FALSE));
    for (i = 0; i < 3; i++) {
        row("timer period", SleepEx(2000, TRUE));
    }
    Sleep(200);
    SetLastError(MARK);
    row("timer period late", SleepEx(0, TRUE));
    CancelWaitableTimer(timer);
    SleepEx(0, TRUE);
    row("timer period canceled", SleepEx(100, TRUE));
    SetWaitableTimer(timer, &due, 20, NULL, NULL, FALSE);
    SetLastError(MARK);
    for (i = 0; i < 3; i++) {
        row("timer period wait", WaitForSingleObject(timer, 2000));
    }
    CancelWaitableTimer(timer);
    SetWaitableTimer(manual, &due, 20, NULL, NULL, FALSE);
    SetLastError(MARK);
    row("timer manual", WaitForSingleObject(manual, 2000));
    row("timer manual stays", WaitForSingleObject(manual, 0));
    CancelWaitableTimer(manual);
    SetLastError(MARK);
    row("timer manual canceled", WaitForSingleObject(manual, 0));
    row("timer negative period", (DWORD)SetWaitableTimer(timer, &due, -1, NULL, NULL, FALSE));
    row("timer resume", (DWORD)SetWaitableTimer(timer, &due, 0, NULL, NULL, TRUE));
    row("timer null due", (DWORD)SetWaitableTimerEx(timer, &due, 0, NULL, NULL, NULL, 0));
    row("timer ex wait", WaitForSingleObject(timer, 2000));
    row("timer ex tolerable", (DWORD)SetWaitableTimerEx(timer, &due, 0, NULL, NULL, NULL, 10));
    row("timer ex wait", WaitForSingleObject(timer, 2000));
    row("timer ex negative tolerable", (DWORD)SetWaitableTimerEx(timer, &due, 0, NULL, NULL, NULL, 0xFFFFFFFFu));
    row("timer ex reason", (DWORD)SetWaitableTimerEx(timer, &due, 0, timed, (LPVOID)'r', &reason, 0));
    row("timer ex called", SleepEx(2000, TRUE));
    reason.version = 1;
    row("timer ex version", (DWORD)SetWaitableTimerEx(timer, &due, 0, NULL, NULL, &reason, 0));
    row("timer ex negative period", (DWORD)SetWaitableTimerEx(timer, &due, -5, NULL, NULL, NULL, 0));
    row("timer ex event", (DWORD)SetWaitableTimerEx(event_auto, &due, 0, NULL, NULL, NULL, 0));
    row("timer ex null", (DWORD)SetWaitableTimerEx(NULL, &due, 0, NULL, NULL, NULL, 0));
    CloseHandle(timer);
    CloseHandle(manual);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    event_auto = CreateEventA(NULL, FALSE, FALSE, NULL);
    event_manual = CreateEventA(NULL, TRUE, FALSE, NULL);
    put("waitex: start\r\n");
    queue();
    signaled();
    nested();
    other();
    joined();
    pulse(FALSE, FALSE);
    pulse(TRUE, FALSE);
    pulse(TRUE, TRUE);
    timers();
    put("waitex: end\r\n");
    ExitProcess(42);
}
