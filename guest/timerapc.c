/*
 * 待機可能タイマの完了の手続きの縦断シナリオ (kernel32 の SetWaitableTimer・SetWaitableTimerEx)。
 *
 * - timer: 手続きと引数、周期、取り消し、設定し直し、期限の許し。
 * - mixed: QueueUserAPC で積んだものとの順、二つのタイマの順、閉じたタイマ、設定したスレッドの終わったタイマ。
 * - reason: SetWaitableTimerEx の理由 (REASON_CONTEXT) の形ごとの答え。例外になる形は、コードと触れた番地を書く。
 *
 * calls は呼ばれた手続きの引数の並びで、時刻には依らない書き方にする。
 */
#include "sehseen.h"

typedef void(WINAPI *APC)(DWORD parameter);
typedef void(WINAPI *TIMED)(LPVOID argument, DWORD low, DWORD high);
typedef struct {
    DWORD version;
    DWORD flags;
    const void *first;
    DWORD id;
    DWORD count;
    const void *strings;
} REASON;

IMPORT DWORD WINAPI QueueUserAPC(APC routine, HANDLE thread, DWORD parameter);
IMPORT DWORD WINAPI SleepEx(DWORD milliseconds, BOOL alertable);
IMPORT DWORD WINAPI WaitForSingleObjectEx(HANDLE handle, DWORD milliseconds, BOOL alertable);
IMPORT HANDLE WINAPI CreateWaitableTimerA(LPVOID security, BOOL manual, LPCSTR name);
IMPORT BOOL WINAPI SetWaitableTimer(HANDLE timer, const LONGLONG *due, LONG period, TIMED routine, LPVOID argument, BOOL resume);
IMPORT BOOL WINAPI SetWaitableTimerEx(HANDLE timer, const LONGLONG *due, LONG period, TIMED routine, LPVOID argument, const REASON *reason, DWORD tolerable);
IMPORT BOOL WINAPI CancelWaitableTimer(HANDLE timer);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define MARK 1234u

static char notes[64];
static DWORD called;
static HANDLE event_auto;

static void note(char what) {
    if (called < sizeof notes - 1) {
        notes[called++] = what;
        notes[called] = 0;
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
    put(notes);
    put("]\r\n");
    called = 0;
    notes[0] = 0;
    SetLastError(MARK);
}

static void WINAPI plain(DWORD parameter) {
    note((char)parameter);
}

static unsigned long long last_given;

static void WINAPI timed(LPVOID argument, DWORD low, DWORD high) {
    unsigned long long now;
    unsigned long long given = ((unsigned long long)high << 32) | low;
    note((char)(DWORD)argument);
    GetSystemTimeAsFileTime(&now);
    /* 渡る時刻は、期限から呼ばれた時までの間。 */
    note(given <= now && now - given < 50000000ull ? '+' : '-');
    note(given >= last_given ? '+' : '-');
    last_given = given;
}

static void timers(void) {
    HANDLE timer = CreateWaitableTimerA(NULL, FALSE, NULL);
    HANDLE manual = CreateWaitableTimerA(NULL, TRUE, NULL);
    LONGLONG due = 0;
    DWORD i;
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
    row("timer ex event", (DWORD)SetWaitableTimerEx(event_auto, &due, 0, NULL, NULL, NULL, 0));
    row("timer ex null", (DWORD)SetWaitableTimerEx(NULL, &due, 0, NULL, NULL, NULL, 0));
    row("timer ex negative period", (DWORD)SetWaitableTimerEx(timer, &due, -5, NULL, NULL, NULL, 0));
    CloseHandle(timer);
    CloseHandle(manual);
}

static HANDLE lent;

static DWORD WINAPI setter(LPVOID parameter) {
    LONGLONG due = -1000000;
    SetWaitableTimer(lent, &due, 0, parameter != NULL ? timed : NULL, (LPVOID)'x', FALSE);
    return 0;
}

static void ended(const char *name, LPVOID routine) {
    HANDLE thread;
    lent = CreateWaitableTimerA(NULL, TRUE, NULL);
    thread = CreateThread(NULL, 0, setter, routine, 0, NULL);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    SetLastError(MARK);
    row(name, WaitForSingleObjectEx(lent, 600, TRUE));
    CloseHandle(lent);
}

static void mixed(void) {
    HANDLE first = CreateWaitableTimerA(NULL, TRUE, NULL);
    HANDLE second = CreateWaitableTimerA(NULL, TRUE, NULL);
    LONGLONG soon = -10000;
    LONGLONG later = -1000000;
    QueueUserAPC(plain, GetCurrentThread(), 'q');
    SetWaitableTimer(first, &soon, 0, timed, (LPVOID)'a', FALSE);
    Sleep(100);
    QueueUserAPC(plain, GetCurrentThread(), 'r');
    SetLastError(MARK);
    row("mixed queued", SleepEx(0, TRUE));
    last_given = 0;
    SetWaitableTimer(second, &later, 0, timed, (LPVOID)'b', FALSE);
    SetWaitableTimer(first, &soon, 0, timed, (LPVOID)'a', FALSE);
    Sleep(200);
    SetLastError(MARK);
    row("mixed two", SleepEx(0, TRUE));
    SetWaitableTimer(first, &soon, 0, timed, (LPVOID)'c', FALSE);
    Sleep(100);
    CloseHandle(first);
    SetLastError(MARK);
    row("mixed closed", SleepEx(0, TRUE));
    SetWaitableTimer(second, &soon, 0, timed, (LPVOID)'d', FALSE);
    Sleep(100);
    SetWaitableTimer(second, &soon, 0, NULL, NULL, FALSE);
    SetLastError(MARK);
    row("mixed cleared", SleepEx(0, TRUE));
    row("mixed cleared wait", WaitForSingleObject(second, 1000));
    SetWaitableTimer(second, &later, 0, timed, (LPVOID)'w', FALSE);
    SetLastError(MARK);
    row("mixed waiting", WaitForSingleObjectEx(second, 1000, TRUE));
    row("mixed waiting left", SleepEx(0, TRUE));
    CloseHandle(second);
    ended("mixed setter ended", (LPVOID)1);
    ended("mixed plain setter ended", NULL);
}

static HANDLE reasoned;
static HANDLE why_timer;
static LONG why_period;
static const void *why_reason;
static const char *why_name;
static DWORD fault_code;
static DWORD fault_address;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    fault_code = record->code;
    fault_address = record->info[1];
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void call_why(void) {
    LONGLONG due = -10000;
    row(why_name, (DWORD)SetWaitableTimerEx(why_timer, &due, why_period, NULL, NULL, why_reason, 0));
}

static void tried(const char *name, HANDLE timer, LONG period, const void *reason) {
    Registration frame;
    why_name = name;
    why_timer = timer;
    why_period = period;
    why_reason = reason;
    SetLastError(MARK);
    if (attempt(&frame, on_fault, call_why) != 0) {
        put(name);
        put_value(" raised", fault_code);
        put_value(" at", fault_address);
        put("\r\n");
    }
}

static void why(const char *name, DWORD version, DWORD flags, const void *first, const void *strings, DWORD count) {
    REASON reason;
    reason.version = version;
    reason.flags = flags;
    reason.first = first;
    reason.id = 1;
    reason.count = count;
    reason.strings = strings;
    tried(name, reasoned, 0, &reason);
}

static const unsigned short wide[] = {'s', 'a', 'k', 'e', 0, 0};
static const unsigned short *const list[] = {wide, wide};

static void reasons(void) {
    REASON reason;
    reasoned = CreateWaitableTimerA(NULL, TRUE, NULL);
    why("reason simple", 0, 1, wide, NULL, 0);
    SetLastError(MARK);
    row("reason simple wait", WaitForSingleObject(reasoned, 1000));
    why("reason simple empty", 0, 1, wide + 4, NULL, 0);
    why("reason simple null", 0, 1, NULL, NULL, 0);
    why("reason simple odd", 0, 1, (const char *)wide + 1, NULL, 0);
    why("reason simple unreadable", 0, 1, (const void *)0x10, NULL, 0);
    why("reason none", 0, 0, wide, NULL, 0);
    why("reason detailed", 0, 2, GetModuleHandleA("kernel32.dll"), NULL, 0);
    why("reason detailed list", 0, 2, GetModuleHandleA("kernel32.dll"), list, 2);
    why("reason detailed null", 0, 2, NULL, NULL, 0);
    why("reason detailed null list", 0, 2, GetModuleHandleA("kernel32.dll"), NULL, 2);
    why("reason both", 0, 3, wide, NULL, 0);
    why("reason other flag", 0, 4, wide, NULL, 0);
    why("reason not specified", 0, 0x80000000u, wide, NULL, 0);
    why("reason version", 1, 1, wide, NULL, 0);
    why("reason version none", 1, 0, NULL, NULL, 0);
    tried("reason struct unreadable", reasoned, 0, (const void *)0x10);
    reason.version = 1;
    reason.flags = 1;
    reason.first = wide;
    reason.id = 1;
    reason.count = 0;
    reason.strings = NULL;
    tried("reason version event", event_auto, 0, &reason);
    tried("reason version period", reasoned, -1, &reason);
    reason.version = 0;
    reason.first = (const void *)0x10;
    tried("reason unreadable event", event_auto, 0, &reason);
    tried("reason unreadable period", reasoned, -1, &reason);
    CloseHandle(reasoned);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    event_auto = CreateEventA(NULL, FALSE, FALSE, NULL);
    put("timerapc: start\r\n");
    timers();
    mixed();
    reasons();
    put("timerapc: end\r\n");
    ExitProcess(42);
}
