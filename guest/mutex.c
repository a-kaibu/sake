/*
 * mutex の縦断シナリオ (kernel32 の CreateMutexA・ReleaseMutex と、mutex の WaitForSingleObject):
 *
 * - 作る・待って持つ・持ったまま待ち直す (数が重なる)・同じ回数だけ放す・持たずに放す (ERROR_NOT_OWNER)。
 * - 初めから持つ mutex を別のスレッドが待つ: 期限つきの待ちは時間切れ、持たないスレッドは放せず、
 *   期限の無い待ちは持ち主が放すまで止まり、放されると持つ。
 * - 持ったまま終わったスレッドの mutex は捨てられ、次に持つスレッドへ WAIT_ABANDONED を一度だけ返す
 *   (待たずに持つときと、待っている間に捨てられたとき)。
 * - 二つのスレッドが同じ mutex の中で数を数える排他。
 * - mutex でないハンドルの ReleaseMutex と、mutex の SetEvent。
 *
 * 各行の前に最後のエラーを 1234 にし、関数の値と最後のエラーを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI CreateMutexA(LPVOID security, BOOL owned, LPCSTR name);
IMPORT BOOL WINAPI ReleaseMutex(HANDLE mutex);

#define MARK 1234u
#define ROUNDS 500u

static HANDLE mutex;
static HANDLE ready;
static DWORD worker_try;
static DWORD worker_release;
static DWORD worker_release_error;
static DWORD worker_got;
static DWORD worker_release_after;
static volatile DWORD total;

/* 関数の値と、その直後の最後のエラーを書く。 */
static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static DWORD WINAPI contender(LPVOID parameter) {
    (void)parameter;
    worker_try = WaitForSingleObject(mutex, 50);
    SetLastError(MARK);
    worker_release = (DWORD)ReleaseMutex(mutex);
    worker_release_error = GetLastError();
    SetEvent(ready);
    worker_got = WaitForSingleObject(mutex, INFINITE);
    worker_release_after = (DWORD)ReleaseMutex(mutex);
    return 7;
}

/* 二度持ったまま終わる。 */
static DWORD WINAPI leaver(LPVOID parameter) {
    (void)parameter;
    WaitForSingleObject(mutex, INFINITE);
    WaitForSingleObject(mutex, INFINITE);
    return 9;
}

/* 持ったことを知らせ、しばらく待ってから持ったまま終わる。 */
static DWORD WINAPI late_leaver(LPVOID parameter) {
    HANDLE never = CreateEventA(NULL, 0, 0, NULL);
    (void)parameter;
    WaitForSingleObject(mutex, INFINITE);
    SetEvent(ready);
    WaitForSingleObject(never, 100);
    CloseHandle(never);
    return 11;
}

static DWORD WINAPI counter(LPVOID parameter) {
    DWORD i;
    (void)parameter;
    for (i = 0; i < ROUNDS; i++) {
        WaitForSingleObject(mutex, INFINITE);
        {
            DWORD seen = total;
            DWORD spin;
            /* 読んでから書くまでの間を空け、排他が無ければ他のスレッドの数え上げを失う。 */
            for (spin = 0; spin < 64u; spin++) {
                __asm__ volatile("" ::: "memory");
            }
            total = seen + 1u;
        }
        ReleaseMutex(mutex);
    }
    return 0;
}

static void own_and_release(void) {
    SetLastError(MARK);
    mutex = CreateMutexA(NULL, FALSE, NULL);
    result("create.made", mutex != NULL);
    SetLastError(MARK);
    result("wait.free", WaitForSingleObject(mutex, 0));
    SetLastError(MARK);
    result("wait.again", WaitForSingleObject(mutex, INFINITE));
    SetLastError(MARK);
    result("release.first", (DWORD)ReleaseMutex(mutex));
    SetLastError(MARK);
    result("release.second", (DWORD)ReleaseMutex(mutex));
    SetLastError(MARK);
    result("release.unowned", (DWORD)ReleaseMutex(mutex));
    SetLastError(MARK);
    result("close", (DWORD)CloseHandle(mutex));
}

static void contend(void) {
    HANDLE thread;
    DWORD code = 0;
    SetLastError(MARK);
    mutex = CreateMutexA(NULL, TRUE, NULL);
    result("create.owned", mutex != NULL);
    ready = CreateEventA(NULL, 0, 0, NULL);
    thread = CreateThread(NULL, 0, contender, NULL, 0, NULL);
    WaitForSingleObject(ready, INFINITE);
    line("contend.blocked", WaitForSingleObject(thread, 200));
    line("contend.try", worker_try);
    line("contend.release", worker_release);
    line("contend.release_error", worker_release_error);
    SetLastError(MARK);
    result("contend.release.main", (DWORD)ReleaseMutex(mutex));
    line("contend.thread", WaitForSingleObject(thread, INFINITE));
    GetExitCodeThread(thread, &code);
    line("contend.code", code);
    line("contend.got", worker_got);
    line("contend.release_after", worker_release_after);
    SetLastError(MARK);
    result("contend.wait.free", WaitForSingleObject(mutex, 0));
    ReleaseMutex(mutex);
    CloseHandle(thread);
    CloseHandle(ready);
    CloseHandle(mutex);
}

static void abandon(void) {
    HANDLE thread;
    mutex = CreateMutexA(NULL, FALSE, NULL);
    thread = CreateThread(NULL, 0, leaver, NULL, 0, NULL);
    line("abandon.thread", WaitForSingleObject(thread, INFINITE));
    CloseHandle(thread);
    SetLastError(MARK);
    result("abandon.wait", WaitForSingleObject(mutex, 0));
    SetLastError(MARK);
    result("abandon.wait.again", WaitForSingleObject(mutex, 0));
    SetLastError(MARK);
    result("abandon.release.first", (DWORD)ReleaseMutex(mutex));
    SetLastError(MARK);
    result("abandon.release.second", (DWORD)ReleaseMutex(mutex));
    SetLastError(MARK);
    result("abandon.release.unowned", (DWORD)ReleaseMutex(mutex));

    ready = CreateEventA(NULL, 0, 0, NULL);
    thread = CreateThread(NULL, 0, late_leaver, NULL, 0, NULL);
    WaitForSingleObject(ready, INFINITE);
    SetLastError(MARK);
    result("abandon.waited", WaitForSingleObject(mutex, INFINITE));
    line("abandon.late.thread", WaitForSingleObject(thread, INFINITE));
    SetLastError(MARK);
    result("abandon.waited.release", (DWORD)ReleaseMutex(mutex));
    CloseHandle(thread);
    CloseHandle(ready);
    CloseHandle(mutex);
}

static void count(void) {
    HANDLE threads[2];
    mutex = CreateMutexA(NULL, FALSE, NULL);
    threads[0] = CreateThread(NULL, 0, counter, NULL, 0, NULL);
    threads[1] = CreateThread(NULL, 0, counter, NULL, 0, NULL);
    line("count.thread0", WaitForSingleObject(threads[0], INFINITE));
    line("count.thread1", WaitForSingleObject(threads[1], INFINITE));
    line("count.total", total);
    SetLastError(MARK);
    result("count.wait.free", WaitForSingleObject(mutex, 0));
    ReleaseMutex(mutex);
    CloseHandle(threads[0]);
    CloseHandle(threads[1]);
}

static void wrong_kinds(void) {
    HANDLE event = CreateEventA(NULL, 0, 0, NULL);
    SetLastError(MARK);
    result("wrong.release_event", (DWORD)ReleaseMutex(event));
    SetLastError(MARK);
    result("wrong.set_mutex", (DWORD)SetEvent(mutex));
    SetLastError(MARK);
    result("wrong.release_closed", (DWORD)ReleaseMutex((HANDLE)0x00FFFFF0));
    CloseHandle(event);
    CloseHandle(mutex);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mutex: start\r\n");
    own_and_release();
    contend();
    abandon();
    count();
    wrong_kinds();
    put("mutex: exit\r\n");
    ExitProcess(42);
}
