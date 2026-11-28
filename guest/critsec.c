/*
 * クリティカルセクションの縦断シナリオ: 初期化した構造の欄、入る・入り直す・試す・抜ける
 * ときの欄、他のスレッドが持つ間の TryEnter と Enter の待ち、二つのスレッドが同じセクションの
 * 中で数を数える排他、削除した後の欄を書く。
 *
 * 待ちの確かめ方: 最初のスレッドが持つ間に、新しいスレッドが入ろうとして待つ。最初のスレッドは
 * 新しいスレッドの終わりを 200 ミリ秒待って時間切れになり (入れていない)、その間の LockCount
 * (待つスレッドが一つ) を書き、抜けると新しいスレッドが入って終わる。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD debug_info;
    DWORD lock_count;
    DWORD recursion_count;
    DWORD owning_thread;
    DWORD lock_semaphore;
    DWORD spin_count;
} CRITICAL_SECTION;

IMPORT void WINAPI InitializeCriticalSection(CRITICAL_SECTION *cs);
IMPORT void WINAPI DeleteCriticalSection(CRITICAL_SECTION *cs);
IMPORT void WINAPI EnterCriticalSection(CRITICAL_SECTION *cs);
IMPORT BOOL WINAPI TryEnterCriticalSection(CRITICAL_SECTION *cs);
IMPORT void WINAPI LeaveCriticalSection(CRITICAL_SECTION *cs);

#define ROUNDS 20000u

static CRITICAL_SECTION section;
static HANDLE started;
static DWORD worker_tried;
static DWORD worker_entered;
static DWORD worker_recursion;
static DWORD worker_owner_ok;
static volatile DWORD total;

static void field(const char *when, const char *name, DWORD value) {
    put(when);
    line(name, value);
}

static void fields(const char *when) {
    field(when, ".lock_count", section.lock_count);
    field(when, ".recursion_count", section.recursion_count);
    field(when, ".owner_is_me", section.owning_thread == GetCurrentThreadId());
    field(when, ".owner_is_zero", section.owning_thread == 0);
    field(when, ".lock_semaphore", section.lock_semaphore);
}

static DWORD WINAPI waiter(LPVOID parameter) {
    (void)parameter;
    worker_tried = (DWORD)TryEnterCriticalSection(&section);
    SetEvent(started);
    EnterCriticalSection(&section);
    worker_entered = 1;
    worker_recursion = section.recursion_count;
    worker_owner_ok = section.owning_thread == GetCurrentThreadId();
    LeaveCriticalSection(&section);
    return 5;
}

static DWORD WINAPI counter(LPVOID parameter) {
    DWORD i;
    (void)parameter;
    for (i = 0; i < ROUNDS; i++) {
        EnterCriticalSection(&section);
        {
            DWORD seen = total;
            DWORD spin;
            /* 読んでから書くまでの間を空け、排他が無ければ他のスレッドの数え上げを失う。 */
            for (spin = 0; spin < 16u; spin++) {
                __asm__ volatile("" ::: "memory");
            }
            total = seen + 1u;
        }
        LeaveCriticalSection(&section);
    }
    return 0;
}

void entry(void) {
    HANDLE thread;
    HANDLE threads[2];
    DWORD code = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("critsec: start\r\n");

    InitializeCriticalSection(&section);
    fields("init");
    line("init.debug_info", section.debug_info);
    line("init.spin_count", section.spin_count);
    EnterCriticalSection(&section);
    fields("enter");
    EnterCriticalSection(&section);
    fields("enter.again");
    line("try.own", (DWORD)TryEnterCriticalSection(&section));
    fields("try.own.fields");
    LeaveCriticalSection(&section);
    LeaveCriticalSection(&section);
    fields("leave.two");
    LeaveCriticalSection(&section);
    fields("leave.all");

    EnterCriticalSection(&section);
    started = CreateEventA(NULL, 0, 0, NULL);
    thread = CreateThread(NULL, 0, waiter, NULL, 0, NULL);
    line("wait.started", WaitForSingleObject(started, INFINITE));
    line("wait.blocked", WaitForSingleObject(thread, 200));
    line("worker.tried", worker_tried);
    line("worker.entered.before", worker_entered);
    fields("contended");
    LeaveCriticalSection(&section);
    line("wait.worker", WaitForSingleObject(thread, INFINITE));
    GetExitCodeThread(thread, &code);
    line("worker.code", code);
    line("worker.entered", worker_entered);
    line("worker.recursion", worker_recursion);
    line("worker.owner_ok", worker_owner_ok);
    fields("after.worker");
    CloseHandle(thread);
    CloseHandle(started);

    line("try.free", (DWORD)TryEnterCriticalSection(&section));
    LeaveCriticalSection(&section);

    threads[0] = CreateThread(NULL, 0, counter, NULL, 0, NULL);
    threads[1] = CreateThread(NULL, 0, counter, NULL, 0, NULL);
    line("wait.counter0", WaitForSingleObject(threads[0], INFINITE));
    line("wait.counter1", WaitForSingleObject(threads[1], INFINITE));
    line("total", total);
    fields("after.counters");
    CloseHandle(threads[0]);
    CloseHandle(threads[1]);

    DeleteCriticalSection(&section);
    line("deleted.debug_info", section.debug_info);
    line("deleted.lock_count", section.lock_count);
    line("deleted.recursion_count", section.recursion_count);
    line("deleted.owning_thread", section.owning_thread);
    line("deleted.lock_semaphore", section.lock_semaphore);
    line("deleted.spin_count", section.spin_count);
    put("critsec: exit\r\n");
    ExitProcess(42);
}
