/*
 * x64 の待つ関数の縦断シナリオ。ハンドルの並びは 8 バイトずつ:
 *
 * - WaitForMultipleObjectsEx のどれか・全て・期限・数の範囲・閉じたハンドル・同じハンドルの二度。
 * - SignalObjectAndWait がイベント・セマフォ・ミューテックスを立ててから待つ形と、立てられない対象。
 * - 待っている間に他のスレッドが立てる形と、持っている者が終わったミューテックス。
 *
 * 各呼び出しの前に最後のエラーを 1234 にし、答えと最後のエラーを書く。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT DWORD WINAPI WaitForMultipleObjectsEx(DWORD count, const HANDLE *handles, BOOL all, DWORD milliseconds, BOOL alertable);
IMPORT DWORD WINAPI SignalObjectAndWait(HANDLE signal, HANDLE wait, DWORD milliseconds, BOOL alertable);
IMPORT DWORD WINAPI SleepEx(DWORD milliseconds, BOOL alertable);
IMPORT HANDLE WINAPI CreateSemaphoreW(LPVOID security, LONG first, LONG most, const WCHAR *name);
IMPORT HANDLE WINAPI CreateMutexW(LPVOID security, BOOL owned, const WCHAR *name);
IMPORT BOOL WINAPI ReleaseMutex(HANDLE mutex);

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
    value(name, WaitForMultipleObjectsEx(count, handles, all, milliseconds, FALSE));
}

static void handed(const char *name, HANDLE signal, HANDLE wait, DWORD milliseconds) {
    SetLastError(MARK);
    value(name, SignalObjectAndWait(signal, wait, milliseconds, FALSE));
}

static void signaled(const char *name, HANDLE handle) {
    line(name, WaitForSingleObject(handle, 0));
}

/* 始めの合図を待ってから、二つを順に立てる。 */
static DWORD WINAPI setter(LPVOID parameter) {
    WaitForSingleObject((HANDLE)parameter, INFINITE);
    SetEvent(wake[0]);
    SleepEx(20, FALSE);
    SetEvent(wake[1]);
    return 5;
}

static DWORD WINAPI abandoner(LPVOID parameter) {
    (void)parameter;
    WaitForSingleObject(mutex, INFINITE);
    return 7;
}

static void finish(const char *name, HANDLE thread) {
    DWORD code = 0;
    WaitForSingleObject(thread, INFINITE);
    GetExitCodeThread(thread, &code);
    CloseHandle(thread);
    line(name, code);
}

void entry(void) {
    DWORD id = 0;
    HANDLE go = CreateEventA(NULL, FALSE, FALSE, NULL);
    HANDLE semaphore = CreateSemaphoreW(NULL, 0, 1, NULL);
    HANDLE closed = CreateEventA(NULL, TRUE, TRUE, NULL);
    HANDLE pair[3];
    HANDLE thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wake[0] = CreateEventA(NULL, FALSE, FALSE, NULL);
    wake[1] = CreateEventA(NULL, FALSE, FALSE, NULL);
    mutex = CreateMutexW(NULL, FALSE, NULL);
    CloseHandle(closed);

    many("none", 2, wake, FALSE, 0);
    many("none for a while", 2, wake, FALSE, 20);
    SetEvent(wake[1]);
    many("the second", 2, wake, FALSE, 0);
    signaled("the second after", wake[1]);
    SetEvent(wake[0]);
    many("all with one", 2, wake, TRUE, 20);
    SetEvent(wake[1]);
    many("all", 2, wake, TRUE, 0);
    signaled("the first after all", wake[0]);
    signaled("the second after all", wake[1]);

    many("no handles", 0, wake, FALSE, 0);
    many("too many handles", 65, wake, FALSE, 0);
    pair[0] = wake[0];
    pair[1] = closed;
    many("a closed handle", 2, pair, FALSE, 0);
    pair[1] = wake[0];
    many("the same twice, any", 2, pair, FALSE, 0);
    many("the same twice, all", 2, pair, TRUE, 0);

    handed("event to a semaphore", go, semaphore, 0);
    signaled("the event it set", go);
    handed("semaphore to itself", semaphore, semaphore, 0);
    handed("semaphore to an event", semaphore, go, 0);
    handed("a full semaphore", semaphore, go, 0);
    signaled("the semaphore", semaphore);
    handed("a mutex of nobody", mutex, go, 0);
    WaitForSingleObject(mutex, INFINITE);
    handed("the mutex to itself", mutex, mutex, 0);
    line("release", ReleaseMutex(mutex));
    line("release again", ReleaseMutex(mutex));
    handed("a closed one to set", closed, go, 0);
    handed("a closed one to wait", go, closed, 0);
    signaled("the event it set", go);

    thread = CreateThread(NULL, 0, setter, go, 0, &id);
    handed("handed over", go, wake[0], INFINITE);
    many("the later one", 2, wake, FALSE, INFINITE);
    finish("setter", thread);

    thread = CreateThread(NULL, 0, setter, go, 0, &id);
    SetEvent(go);
    many("both in time", 2, wake, TRUE, INFINITE);
    finish("setter", thread);

    finish("abandoner", CreateThread(NULL, 0, abandoner, NULL, 0, &id));
    pair[0] = wake[0];
    pair[1] = mutex;
    many("an abandoned mutex", 2, pair, FALSE, INFINITE);
    many("the mutex I own", 2, pair, FALSE, 0);

    SetLastError(MARK);
    value("sleep", SleepEx(1, TRUE));
    put("x64waits: done\r\n");
    ExitProcess(42);
}
