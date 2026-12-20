/*
 * クリティカルセクションの初期化し直しと、他のスレッドが持つセクションの削除。
 *
 * - 持ったまま (入り直した数 2) のセクションを消さずに初期化し直すと、欄は初めの初期化と同じになり、
 *   そのまま入る・抜けるができる。
 * - 待つスレッドがあって合図の欄 (LockSemaphore) が使われた後のセクションも、初期化し直すと初めの形になる。
 *   待たせた後の DebugInfo は記録 (RTL_CRITICAL_SECTION_DEBUG) を指すので、番地の代わりに記録の欄を書く。
 *   待たせるのを二度繰り返し、SpinCount の変わり方も書く。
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

/* DebugInfo: 0・記録なしの印 (-1) ならその値、記録を指すなら 1 と記録の欄 (Type・CriticalSection が
 * このセクションか・EntryCount・ContentionCount・Flags)。 */
static void debug_info(const char *when) {
    const DWORD *record = (const DWORD *)section.debug_info;
    if (section.debug_info == 0 || section.debug_info == 0xFFFFFFFFu) {
        field(when, ".debug_info", section.debug_info);
        return;
    }
    field(when, ".debug_info", 1);
    field(when, ".debug.type", record[0] & 0xFFFFu);
    field(when, ".debug.section", record[1] == (DWORD)&section);
    field(when, ".debug.entry_count", record[4]);
    field(when, ".debug.contention_count", record[5]);
    field(when, ".debug.flags", record[6]);
}

static void fields(const char *when) {
    debug_info(when);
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
    EnterCriticalSection(&section);
    thread = CreateThread(NULL, 0, waiter, NULL, 0, NULL);
    line("waiter2.started", WaitForSingleObject(entered, INFINITE));
    line("waiter2.blocked", WaitForSingleObject(thread, 200));
    LeaveCriticalSection(&section);
    line("waiter2.done", WaitForSingleObject(thread, INFINITE));
    CloseHandle(thread);
    fields("contended2");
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
