/*
 * クリティカルセクションの初期化し直しと、他のスレッドが持つセクションの削除。
 *
 * - 持ったまま (入り直した数 2) のセクションを消さずに初期化し直すと、欄は初めの初期化と同じになり、
 *   そのまま入る・抜けるができる。
 * - 待つスレッドがあって合図の欄 (LockSemaphore) が使われた後のセクションも、初期化し直すと初めの形になる。
 * - 他のスレッドが持つ (呼んだスレッドは持たない) セクションを削除すると、欄は全て 0 になる。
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

static CRITICAL_SECTION section;
static HANDLE entered;
static HANDLE release;

static void field(const char *when, const char *name, DWORD value) {
    put(when);
    line(name, value);
}

static void fields(const char *when) {
    field(when, ".debug_info", section.debug_info);
    field(when, ".lock_count", section.lock_count);
    field(when, ".recursion_count", section.recursion_count);
    field(when, ".owner_is_me", section.owning_thread == GetCurrentThreadId());
    field(when, ".owner_is_zero", section.owning_thread == 0);
    field(when, ".lock_semaphore", section.lock_semaphore);
    field(when, ".spin_count", section.spin_count);
}

/* セクションに入り、合図を送って、抜けずに解放の合図を待って終わる。 */
static DWORD WINAPI holder(LPVOID parameter) {
    (void)parameter;
    EnterCriticalSection(&section);
    SetEvent(entered);
    WaitForSingleObject(release, INFINITE);
    return 7;
}

/* 持ち主が抜けるまで待って入り、抜ける。 */
static DWORD WINAPI waiter(LPVOID parameter) {
    (void)parameter;
    SetEvent(entered);
    EnterCriticalSection(&section);
    LeaveCriticalSection(&section);
    return 9;
}

void entry(void) {
    HANDLE thread;
    DWORD code = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("csreinit: start\r\n");

    InitializeCriticalSection(&section);
    EnterCriticalSection(&section);
    EnterCriticalSection(&section);
    fields("held");
    InitializeCriticalSection(&section);
    fields("reinit.held");
    EnterCriticalSection(&section);
    fields("reinit.enter");
    LeaveCriticalSection(&section);
    fields("reinit.leave");

    /* 待つスレッドに合図の欄を使わせてから初期化し直す。 */
    entered = CreateEventA(NULL, 0, 0, NULL);
    release = CreateEventA(NULL, 0, 0, NULL);
    EnterCriticalSection(&section);
    thread = CreateThread(NULL, 0, waiter, NULL, 0, NULL);
    line("waiter.started", WaitForSingleObject(entered, INFINITE));
    line("waiter.blocked", WaitForSingleObject(thread, 200));
    LeaveCriticalSection(&section);
    line("waiter.done", WaitForSingleObject(thread, INFINITE));
    GetExitCodeThread(thread, &code);
    line("waiter.code", code);
    CloseHandle(thread);
    fields("contended");
    InitializeCriticalSection(&section);
    fields("reinit.contended");
    line("reinit.contended.try", (DWORD)TryEnterCriticalSection(&section));
    LeaveCriticalSection(&section);

    /* 他のスレッドが持つセクションを削除する。 */
    thread = CreateThread(NULL, 0, holder, NULL, 0, NULL);
    line("holder.entered", WaitForSingleObject(entered, INFINITE));
    fields("elsewhere");
    DeleteCriticalSection(&section);
    fields("deleted.elsewhere");
    SetEvent(release);
    line("holder.done", WaitForSingleObject(thread, INFINITE));
    GetExitCodeThread(thread, &code);
    line("holder.code", code);
    CloseHandle(thread);
    CloseHandle(entered);
    CloseHandle(release);
    put("csreinit: exit\r\n");
    ExitProcess(42);
}
