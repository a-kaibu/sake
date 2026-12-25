/*
 * 合図してから待つ縦断シナリオ (kernel32 の SignalObjectAndWait)。
 *
 * - joined: 合図する物と待つ物の種類ごとの答えと、失敗した後に合図が立っているか。
 * - order: 合図する物と待つ物の両方に誤りがあるときの最後のエラー。
 * - handed: 待っている他のスレッドに mutex を渡して、その終わりを待つ。
 *
 * calls は呼ばれた手続きの引数の並び。
 */
#include "out.h"

typedef void(WINAPI *APC)(DWORD parameter);

IMPORT DWORD WINAPI SignalObjectAndWait(HANDLE signal, HANDLE wait, DWORD milliseconds, BOOL alertable);
IMPORT DWORD WINAPI QueueUserAPC(APC routine, HANDLE thread, DWORD parameter);
IMPORT DWORD WINAPI SleepEx(DWORD milliseconds, BOOL alertable);
IMPORT HANDLE WINAPI CreateEventExA(LPVOID security, LPCSTR name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI CreateMutexA(LPVOID security, BOOL owner, LPCSTR name);
IMPORT HANDLE WINAPI CreateMutexExA(LPVOID security, LPCSTR name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI CreateSemaphoreA(LPVOID security, LONG initial, LONG maximum, LPCSTR name);
IMPORT HANDLE WINAPI CreateSemaphoreExA(LPVOID security, LONG initial, LONG maximum, LPCSTR name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI CreateWaitableTimerA(LPVOID security, BOOL manual, LPCSTR name);
IMPORT BOOL WINAPI ReleaseMutex(HANDLE mutex);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT HANDLE WINAPI GetCurrentThread(void);

#define MARK 1234u
#define SYNCHRONIZE 0x100000u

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

/* 誤りの重なり。silent は合図する権利の無いイベント、deaf は待つ権利の無いイベント。 */
static void order(void) {
    HANDLE silent = CreateEventExA(NULL, NULL, 0, SYNCHRONIZE);
    HANDLE deaf = CreateEventExA(NULL, NULL, 0, 2);
    HANDLE stuck = CreateSemaphoreExA(NULL, 0, 1, NULL, 0, SYNCHRONIZE);
    HANDLE full = CreateSemaphoreA(NULL, 1, 1, NULL);
    HANDLE plain_mutex = CreateMutexExA(NULL, NULL, 1, SYNCHRONIZE);
    HANDLE timer = CreateWaitableTimerA(NULL, TRUE, NULL);
    SetLastError(MARK);
    row("order silent", SignalObjectAndWait(silent, event_auto, 0, FALSE));
    row("order silent semaphore", SignalObjectAndWait(stuck, event_auto, 0, FALSE));
    row("order limited mutex", SignalObjectAndWait(plain_mutex, event_auto, 0, FALSE));
    row("order timer", SignalObjectAndWait(timer, event_auto, 0, FALSE));
    row("order process", SignalObjectAndWait((HANDLE)-1, event_auto, 0, FALSE));
    row("order out", SignalObjectAndWait(out, event_auto, 0, FALSE));
    row("order deaf", SignalObjectAndWait(event_auto, deaf, 0, FALSE));
    row("order deaf left", WaitForSingleObject(event_auto, 0));
    row("order silent null", SignalObjectAndWait(silent, NULL, 0, FALSE));
    row("order null deaf", SignalObjectAndWait(NULL, deaf, 0, FALSE));
    row("order thread deaf", SignalObjectAndWait(GetCurrentThread(), deaf, 0, FALSE));
    row("order full deaf", SignalObjectAndWait(full, deaf, 0, FALSE));
    row("order full null", SignalObjectAndWait(full, NULL, 0, FALSE));
    row("order self", SignalObjectAndWait(event_auto, (HANDLE)-1, 20, FALSE));
    row("order self left", WaitForSingleObject(event_auto, 0));
    QueueUserAPC(plain, GetCurrentThread(), 'a');
    row("order alertable full", SignalObjectAndWait(full, event_auto, 0, TRUE));
    row("order alertable taken", SignalObjectAndWait(event_auto, event_auto, 0, TRUE));
    row("order alertable left", SignalObjectAndWait(event_auto, event_auto, 0, TRUE));
    CloseHandle(silent);
    CloseHandle(deaf);
    CloseHandle(stuck);
    CloseHandle(full);
    CloseHandle(plain_mutex);
    CloseHandle(timer);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    event_auto = CreateEventA(NULL, FALSE, FALSE, NULL);
    event_manual = CreateEventA(NULL, TRUE, FALSE, NULL);
    put("signalwait: start\r\n");
    joined();
    order();
    put("signalwait: end\r\n");
    ExitProcess(42);
}
