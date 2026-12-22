/*
 * 複数の対象を待つ WaitForMultipleObjects、セキュリティ属性を付けた CreateThread、GetThreadPriority の縦断シナリオ
 * (体験版 2199 の音のスレッドは、SECURITY_ATTRIBUTES {12, NULL, TRUE} で作り、イベントの並びを INFINITE で待つ)。
 *
 * 各呼び出しの前に最後のエラーを 1234 にし、答えと最後のエラーを書く:
 * - どれか: 一つ・後ろだけ・二つともシグナル (小さい位置)、自動のイベントは返した一つだけが戻る、期限 0 と 20 ms、待っている間に
 *   他のスレッドが立てる。
 * - 全て: 一つだけシグナル (期限切れで、立っていた自動のイベントは戻らない)、全てシグナル、待っている間に揃う。
 * - 数 0・65、同じハンドルの二度 (どれか・全て)、閉じたハンドルを含む、NULL のハンドルを含む、スレッドとセマフォとミューテックス、
 *   持っている者が終わったミューテックス、自分が持っているミューテックス、放されるまで待つミューテックス、写像。
 * - 優先度: 始めの値、置いた値、作ったスレッド、終わったスレッド、閉じたハンドル、スレッドでないハンドル。
 */
#include "out.h"

typedef struct {
    DWORD length;
    LPVOID descriptor;
    BOOL inherit;
} SECURITY_ATTRIBUTES;

IMPORT DWORD WINAPI WaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD milliseconds);
IMPORT int WINAPI GetThreadPriority(HANDLE thread);
IMPORT BOOL WINAPI SetThreadPriority(HANDLE thread, int priority);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT HANDLE WINAPI CreateSemaphoreA(LPVOID security, LONG first, LONG most, LPCSTR name);
IMPORT HANDLE WINAPI CreateMutexA(LPVOID security, BOOL owned, LPCSTR name);
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);
IMPORT BOOL WINAPI ReleaseMutex(HANDLE mutex);
IMPORT HANDLE WINAPI CreateFileMappingA(HANDLE file, LPVOID security, DWORD protect, DWORD high, DWORD low, LPCSTR name);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define MARK 1234u

static HANDLE wake[2];
static HANDLE mutex;

static void value(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void many(const char *name, DWORD count, const HANDLE *handles, BOOL all, DWORD milliseconds) {
    SetLastError(MARK);
    value(name, WaitForMultipleObjects(count, handles, all, milliseconds));
}

static void signaled(const char *name, HANDLE handle) {
    line(name, WaitForSingleObject(handle, 0));
}

static DWORD WINAPI setter(LPVOID parameter) {
    DWORD which = (DWORD)parameter;
    Sleep(20);
    if (which & 1u) {
        SetEvent(wake[0]);
    }
    if (which & 2u) {
        SetEvent(wake[1]);
    }
    return which;
}

static DWORD WINAPI abandoner(LPVOID parameter) {
    (void)parameter;
    WaitForSingleObject(mutex, INFINITE);
    return 7;
}

/* ミューテックスを 20 ms 持ってから放す。 */
static DWORD WINAPI holder(LPVOID parameter) {
    WaitForSingleObject(mutex, INFINITE);
    SetEvent((HANDLE)parameter);
    Sleep(20);
    ReleaseMutex(mutex);
    return 8;
}

static DWORD WINAPI prioritized(LPVOID parameter) {
    (void)parameter;
    return (DWORD)GetThreadPriority(GetCurrentThread());
}

static HANDLE start(DWORD which) {
    DWORD id = 0;
    return CreateThread(NULL, 0, setter, (LPVOID)which, 0, &id);
}

static void thread_wait(HANDLE thread) {
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
}

void entry(void) {
    HANDLE automatic[2];
    HANDLE manual[2];
    HANDLE pair[2];
    HANDLE crowd[65];
    HANDLE thread;
    HANDLE semaphore;
    HANDLE closed;
    SECURITY_ATTRIBUTES security;
    DWORD id = 0;
    DWORD code = 0;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("waitmany: start\r\n");
    automatic[0] = CreateEventA(NULL, FALSE, FALSE, NULL);
    automatic[1] = CreateEventA(NULL, FALSE, FALSE, NULL);
    manual[0] = CreateEventA(NULL, TRUE, FALSE, NULL);
    manual[1] = CreateEventA(NULL, TRUE, TRUE, NULL);

    many("any.none", 2, automatic, FALSE, 0);
    many("any.timeout", 2, automatic, FALSE, 20);
    SetEvent(automatic[1]);
    many("any.second", 2, automatic, FALSE, 0);
    signaled("any.second.0", automatic[0]);
    signaled("any.second.1", automatic[1]);
    SetEvent(automatic[0]);
    SetEvent(automatic[1]);
    many("any.both", 2, automatic, FALSE, INFINITE);
    signaled("any.both.0", automatic[0]);
    signaled("any.both.1", automatic[1]);
    many("any.manual", 2, manual, FALSE, INFINITE);
    signaled("any.manual.1", manual[1]);
    many("any.one", 1, &manual[1], FALSE, INFINITE);

    SetEvent(automatic[0]);
    many("all.one", 2, automatic, TRUE, 0);
    many("all.one.timeout", 2, automatic, TRUE, 20);
    signaled("all.one.0", automatic[0]);
    SetEvent(automatic[0]);
    SetEvent(automatic[1]);
    many("all.both", 2, automatic, TRUE, INFINITE);
    signaled("all.both.0", automatic[0]);
    signaled("all.both.1", automatic[1]);

    wake[0] = automatic[0];
    wake[1] = automatic[1];
    thread = start(2);
    many("any.blocked", 2, automatic, FALSE, INFINITE);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    thread = start(3);
    many("all.blocked", 2, automatic, TRUE, INFINITE);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    signaled("all.blocked.0", automatic[0]);

    many("count.zero", 0, automatic, FALSE, 0);
    many("count.zero.all", 0, automatic, TRUE, 0);
    for (i = 0; i < 65; i++) {
        crowd[i] = CreateEventA(NULL, TRUE, i >= 63, NULL);
    }
    many("count.64", 64, crowd, FALSE, 0);
    many("count.65", 65, crowd, FALSE, 0);
    pair[0] = manual[1];
    pair[1] = manual[1];
    many("twice.any", 2, pair, FALSE, 0);
    many("twice.all", 2, pair, TRUE, 0);
    closed = CreateEventA(NULL, TRUE, TRUE, NULL);
    CloseHandle(closed);
    pair[1] = closed;
    many("closed.any", 2, pair, FALSE, 0);
    pair[1] = NULL;
    many("null.any", 2, pair, FALSE, 0);

    semaphore = CreateSemaphoreA(NULL, 1, 2, NULL);
    mutex = CreateMutexA(NULL, FALSE, NULL);
    pair[0] = semaphore;
    pair[1] = mutex;
    many("mixed.all", 2, pair, TRUE, 0);
    signaled("mixed.semaphore", semaphore);
    many("mixed.mutex", 2, pair, FALSE, 0);
    line("mixed.release", (DWORD)ReleaseMutex(mutex));
    line("mixed.release.again", (DWORD)ReleaseMutex(mutex));
    line("mixed.release.over", (DWORD)ReleaseMutex(mutex));

    security.length = sizeof security;
    security.descriptor = NULL;
    security.inherit = TRUE;
    SetLastError(MARK);
    thread = CreateThread(&security, 0, abandoner, NULL, 0, &id);
    value("secure", thread != NULL);
    line("secure.id", id != 0);
    pair[0] = automatic[0];
    pair[1] = thread;
    many("thread.any", 2, pair, FALSE, INFINITE);
    GetExitCodeThread(thread, &code);
    line("thread.code", code);
    pair[1] = mutex;
    many("abandoned.any", 2, pair, FALSE, 0);
    line("abandoned.release", (DWORD)ReleaseMutex(mutex));
    line("abandoned.release.over", (DWORD)ReleaseMutex(mutex));

    /* 捨てられたミューテックスを「全て」で取る。次は捨てられていない。 */
    CloseHandle(thread);
    thread_wait(CreateThread(NULL, 0, abandoner, NULL, 0, &id));
    pair[0] = manual[1];
    many("abandoned.all", 2, pair, TRUE, 0);
    many("abandoned.all.again", 2, pair, TRUE, 0);
    line("abandoned.all.release", (DWORD)ReleaseMutex(mutex));
    line("abandoned.all.release.again", (DWORD)ReleaseMutex(mutex));
    line("abandoned.all.release.over", (DWORD)ReleaseMutex(mutex));

    /* 自分が持っているミューテックスはシグナルで、持った数が増える。手前のシグナルの対象が先に選ばれる。 */
    WaitForSingleObject(mutex, 0);
    pair[0] = automatic[0];
    many("owned.any", 2, pair, FALSE, 0);
    SetEvent(automatic[0]);
    many("owned.any.before", 2, pair, FALSE, 0);
    many("owned.all.none", 2, pair, TRUE, 0);
    SetEvent(automatic[0]);
    many("owned.all", 2, pair, TRUE, 0);
    many("owned.alone", 1, &mutex, TRUE, INFINITE);
    line("owned.release.0", (DWORD)ReleaseMutex(mutex));
    line("owned.release.1", (DWORD)ReleaseMutex(mutex));
    line("owned.release.2", (DWORD)ReleaseMutex(mutex));
    line("owned.release.3", (DWORD)ReleaseMutex(mutex));
    line("owned.release.over", (DWORD)ReleaseMutex(mutex));

    /* 他のスレッドが持っているミューテックスを、放されるまで待つ。 */
    thread = CreateThread(NULL, 0, holder, automatic[1], 0, &id);
    WaitForSingleObject(automatic[1], INFINITE);
    many("held.none", 2, pair, FALSE, 0);
    many("held.any", 2, pair, FALSE, INFINITE);
    line("held.any.release", (DWORD)ReleaseMutex(mutex));
    line("held.any.release.over", (DWORD)ReleaseMutex(mutex));
    thread_wait(thread);
    thread = CreateThread(NULL, 0, holder, automatic[1], 0, &id);
    WaitForSingleObject(automatic[1], INFINITE);
    pair[0] = manual[1];
    many("held.all", 2, pair, TRUE, INFINITE);
    line("held.all.release", (DWORD)ReleaseMutex(mutex));
    thread_wait(thread);

    /* 写像のハンドルは待てない。最初の待てないハンドルの誤りになる。 */
    closed = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, 4 /* PAGE_READWRITE */, 0, 4096, NULL);
    pair[0] = closed;
    pair[1] = NULL;
    many("section.first", 2, pair, FALSE, 0);
    pair[0] = NULL;
    pair[1] = closed;
    many("section.second", 2, pair, FALSE, 0);
    CloseHandle(closed);
    thread = CreateThread(NULL, 0, abandoner, NULL, 0, &id);
    WaitForSingleObject(thread, INFINITE);

    SetLastError(MARK);
    value("priority.first", (DWORD)GetThreadPriority(GetCurrentThread()));
    SetLastError(MARK);
    value("priority.set", (DWORD)SetThreadPriority(GetCurrentThread(), 2));
    SetLastError(MARK);
    value("priority.after", (DWORD)GetThreadPriority(GetCurrentThread()));
    SetLastError(MARK);
    value("priority.idle", (DWORD)SetThreadPriority(GetCurrentThread(), -15));
    value("priority.idle.after", (DWORD)GetThreadPriority(GetCurrentThread()));
    value("priority.critical", (DWORD)SetThreadPriority(GetCurrentThread(), 15));
    value("priority.critical.after", (DWORD)GetThreadPriority(GetCurrentThread()));
    value("priority.bad", (DWORD)SetThreadPriority(GetCurrentThread(), 5));
    value("priority.bad.after", (DWORD)GetThreadPriority(GetCurrentThread()));
    SetThreadPriority(GetCurrentThread(), 0);
    SetLastError(MARK);
    value("priority.exited", (DWORD)GetThreadPriority(thread));
    SetLastError(MARK);
    value("priority.exited.set", (DWORD)SetThreadPriority(thread, 1));
    SetLastError(MARK);
    value("priority.exited.after", (DWORD)GetThreadPriority(thread));
    CloseHandle(thread);
    SetLastError(MARK);
    value("priority.closed", (DWORD)GetThreadPriority(thread));
    SetLastError(MARK);
    value("priority.event", (DWORD)GetThreadPriority(manual[0]));
    thread = CreateThread(NULL, 0, prioritized, NULL, 4 /* CREATE_SUSPENDED */, &id);
    SetLastError(MARK);
    value("priority.created", (DWORD)GetThreadPriority(thread));
    SetLastError(MARK);
    value("priority.created.set", (DWORD)SetThreadPriority(thread, -1));
    line("priority.resume", ResumeThread(thread));
    WaitForSingleObject(thread, INFINITE);
    GetExitCodeThread(thread, &code);
    line("priority.own", code);
    put("waitmany: end\r\n");
    ExitProcess(42);
}
