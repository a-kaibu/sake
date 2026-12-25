/*
 * 警告可能な待ちと APC の縦断シナリオ (kernel32 の QueueUserAPC・SleepEx・WaitForSingleObjectEx・WaitForMultipleObjectsEx・
 * GetQueuedCompletionStatusEx)。
 *
 * - queue: APC を積んで警告可能に待ったときの、呼ばれる順と答え。警告可能でない待ちは呼ばない。
 * - signaled: 待つ物が既に合図しているときの APC との順。
 * - nested: 手続きの中で積んだ APC と、手続きの中の警告可能な待ち。
 * - port: 完了ポートの知らせを警告可能に待つときの APC と、書かれる数。
 * - other: 始まる前のスレッド・終わったスレッド・違うハンドル。
 * - blocked: 待っている他のスレッドに積む。解けた後に、待っていた物が使えるか。
 * - self: 自分のプロセスとスレッドのハンドル。疑似ハンドルは一つだけ待つときに使える。
 *
 * calls は呼ばれた手続きの引数の並びで、他のスレッドの分はスレッドの終わりを待ってから書く。
 */
#include "out.h"

typedef void(WINAPI *APC)(DWORD parameter);
typedef struct {
    DWORD key;
    LPVOID overlapped;
    DWORD internal;
    DWORD count;
} ENTRY;

IMPORT DWORD WINAPI QueueUserAPC(APC routine, HANDLE thread, DWORD parameter);
IMPORT DWORD WINAPI SleepEx(DWORD milliseconds, BOOL alertable);
IMPORT DWORD WINAPI WaitForSingleObjectEx(HANDLE handle, DWORD milliseconds, BOOL alertable);
IMPORT DWORD WINAPI WaitForMultipleObjectsEx(DWORD count, const HANDLE *handles, BOOL all, DWORD milliseconds, BOOL alertable);
IMPORT HANDLE WINAPI CreateIoCompletionPort(HANDLE file, HANDLE port, DWORD key, DWORD threads);
IMPORT BOOL WINAPI GetQueuedCompletionStatusEx(HANDLE port, ENTRY *entries, DWORD room, DWORD *removed, DWORD milliseconds,
                                               BOOL alertable);
IMPORT BOOL WINAPI PostQueuedCompletionStatus(HANDLE port, DWORD count, DWORD key, LPVOID overlapped);
IMPORT HANDLE WINAPI CreateMutexA(LPVOID security, BOOL owner, LPCSTR name);
IMPORT BOOL WINAPI ReleaseMutex(HANDLE mutex);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);
IMPORT HANDLE WINAPI OpenThread(DWORD access, BOOL inherit, DWORD id);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD id);
IMPORT BOOL WINAPI DuplicateHandle(HANDLE from_process, HANDLE source, HANDLE to_process, HANDLE *target, DWORD access, BOOL inherit, DWORD options);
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

static HANDLE port;
static HANDLE mutex;

/* ポートから警告可能に受け、受けた数と最初の値を書く。 */
static void take(const char *name, HANDLE from, DWORD milliseconds, BOOL alertable) {
    ENTRY entries[2];
    DWORD removed = 0x5555u;
    BOOL ok;
    entries[0].key = 0x6666u;
    SetLastError(MARK);
    ok = GetQueuedCompletionStatusEx(from, entries, 2, &removed, milliseconds, alertable);
    row(name, (DWORD)ok);
    line("  removed", removed);
    line("  key", entries[0].key);
}

static void ports(void) {
    HANDLE self = GetCurrentThread();
    QueueUserAPC(plain, self, 'a');
    take("port plain", port, 0, FALSE);
    take("port zero", port, 0, TRUE);
    take("port empty", port, 0, TRUE);
    QueueUserAPC(plain, self, 'a');
    QueueUserAPC(plain, self, 'b');
    take("port wait", port, 1000, TRUE);
    PostQueuedCompletionStatus(port, 3, 7, NULL);
    QueueUserAPC(plain, self, 'a');
    take("port packet", port, 1000, TRUE);
    take("port packet left", port, 0, TRUE);
    take("port packet last", port, 0, TRUE);
    QueueUserAPC(failing, self, 'a');
    take("port error", port, 0, TRUE);
    QueueUserAPC(plain, self, 'a');
    take("port bad handle", event_auto, 0, TRUE);
    SetLastError(MARK);
    row("port drained", SleepEx(0, TRUE));
}

static DWORD WINAPI starter(LPVOID parameter) {
    note('s');
    note(SleepEx(0, TRUE) == 0 ? '0' : 'I');
    (void)parameter;
    return 6;
}

static void other(void) {
    DWORD id;
    HANDLE limited;
    HANDLE thread = CreateThread(NULL, 0, starter, NULL, 4, &id);
    SetLastError(MARK);
    row("other suspended", QueueUserAPC(plain, thread, 'a'));
    limited = OpenThread(0x10, FALSE, id);
    SetLastError(MARK);
    row("other set context", QueueUserAPC(requeue, limited, 'b'));
    CloseHandle(limited);
    limited = OpenThread(0x1FFFFF & ~0x10u, FALSE, id);
    SetLastError(MARK);
    row("other no set context", QueueUserAPC(plain, limited, 'c'));
    CloseHandle(limited);
    ResumeThread(thread);
    SetLastError(MARK);
    row("other resumed", WaitForSingleObject(thread, INFINITE));
    row("other ended", QueueUserAPC(plain, thread, 'a'));
    CloseHandle(thread);
    SetLastError(MARK);
    row("other null", QueueUserAPC(plain, NULL, 'a'));
    row("other event", QueueUserAPC(plain, event_auto, 'a'));
}

/* 待ち方ごとに待ち、答えを終了コードにする。 */
static DWORD WINAPI waiter(LPVOID parameter) {
    HANDLE both[2];
    ENTRY entry;
    DWORD removed = 0x5555u;
    DWORD result;
    both[0] = event_auto;
    both[1] = mutex;
    SetEvent(event_manual);
    switch ((DWORD)parameter) {
    case 0:
        return SleepEx(INFINITE, TRUE);
    case 1:
        return WaitForSingleObjectEx(event_auto, INFINITE, TRUE);
    case 2:
        return WaitForSingleObjectEx(mutex, INFINITE, TRUE);
    case 3:
        return WaitForMultipleObjectsEx(2, both, FALSE, INFINITE, TRUE);
    case 4:
        return WaitForMultipleObjectsEx(2, both, TRUE, INFINITE, TRUE);
    case 5:
        result = (DWORD)GetQueuedCompletionStatusEx(port, &entry, 1, &removed, INFINITE, TRUE);
        return result * 0x1000000u + removed * 0x10000u + GetLastError();
    case 6:
        result = WaitForSingleObject(event_auto, 200);
        note('-');
        return result * 0x10000u + SleepEx(0, TRUE);
    default:
        return WaitForSingleObject(event_auto, 200);
    }
}

static void blocked(const char *name, DWORD how) {
    HANDLE thread = CreateThread(NULL, 0, waiter, (LPVOID)how, 0, NULL);
    DWORD queued;
    DWORD code = 0;
    WaitForSingleObject(event_manual, INFINITE);
    Sleep(60);
    queued = QueueUserAPC(plain, thread, 'a');
    WaitForSingleObject(thread, INFINITE);
    GetExitCodeThread(thread, &code);
    CloseHandle(thread);
    ResetEvent(event_manual);
    put("blocked ");
    put(name);
    put_value(" queued", queued);
    SetLastError(MARK);
    row("", code);
}

static void blockeds(void) {
    blocked("sleep", 0);
    blocked("event", 1);
    SetEvent(event_auto);
    row("blocked event after", WaitForSingleObject(event_auto, 0));
    row("blocked event taken", WaitForSingleObject(event_auto, 0));
    WaitForSingleObject(mutex, INFINITE);
    blocked("mutex", 2);
    blocked("any", 3);
    blocked("all", 4);
    row("blocked mutex released", (DWORD)ReleaseMutex(mutex));
    row("blocked mutex after", WaitForSingleObject(mutex, 0));
    row("blocked mutex given back", (DWORD)ReleaseMutex(mutex));
    blocked("port", 5);
    PostQueuedCompletionStatus(port, 3, 8, NULL);
    take("blocked port after", port, 0, FALSE);
    blocked("deaf", 6);
    blocked("never", 7);
}

/* 自分のプロセスとスレッドは、待っている間は合図されない。 */
static void selves(void) {
    HANDLE both[2];
    HANDLE copy = NULL;
    HANDLE limited;
    DuplicateHandle(GetCurrentProcess(), GetCurrentProcess(), GetCurrentProcess(), &copy, 0, FALSE, 2);
    limited = OpenProcess(0x400, FALSE, GetCurrentProcessId());
    both[0] = GetCurrentThread();
    both[1] = event_manual;
    SetLastError(MARK);
    row("self process", WaitForSingleObject(GetCurrentProcess(), 0));
    row("self process later", WaitForSingleObject(GetCurrentProcess(), 20));
    row("self thread", WaitForSingleObject(GetCurrentThread(), 0));
    row("self thread later", WaitForSingleObject(GetCurrentThread(), 20));
    row("self copy later", WaitForSingleObject(copy, 20));
    row("self limited", WaitForSingleObject(limited, 0));
    QueueUserAPC(plain, GetCurrentThread(), 'a');
    row("self limited alertable", WaitForSingleObjectEx(limited, 0, TRUE));
    row("self process alertable", WaitForSingleObjectEx(GetCurrentProcess(), 1000, TRUE));
    row("self any", WaitForMultipleObjectsEx(2, both, FALSE, 0, FALSE));
    both[0] = GetCurrentProcess();
    row("self process any", WaitForMultipleObjectsEx(2, both, FALSE, 0, FALSE));
    CloseHandle(limited);
    CloseHandle(copy);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    event_auto = CreateEventA(NULL, FALSE, FALSE, NULL);
    event_manual = CreateEventA(NULL, TRUE, FALSE, NULL);
    mutex = CreateMutexA(NULL, FALSE, NULL);
    port = CreateIoCompletionPort(INVALID_HANDLE_VALUE, NULL, 0, 0);
    put("apcwait: start\r\n");
    queue();
    signaled();
    nested();
    ports();
    other();
    blockeds();
    selves();
    put("apcwait: end\r\n");
    ExitProcess(42);
}
