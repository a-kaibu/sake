/*
 * 回る回数を使い切ったクリティカルセクションで待つ縦断シナリオ (体験版 35b2 の mono.dll は一つのセクションで
 * 2000 回を超えて待つ)。
 *
 * - 既定の動的な回数 (0x020007D0) のセクションで 2005 回待たせ、終わりの頃の SpinCount と記録の回数を書く。
 * - SpinCount の欄に小さい回数を置いて待たせ、変わらなくなる所を書く (動的の印の有無、他の印の有無)。
 * 待つスレッドが LockCount に数えられてから抜けるので、毎回必ず待つ。
 */
#include "out.h"

typedef struct {
    DWORD debug_info;
    volatile LONG lock_count;
    LONG recursion_count;
    DWORD owning_thread;
    DWORD lock_semaphore;
    volatile DWORD spin_count;
} CRITICAL_SECTION;

IMPORT void WINAPI InitializeCriticalSection(CRITICAL_SECTION *cs);
IMPORT BOOL WINAPI InitializeCriticalSectionAndSpinCount(CRITICAL_SECTION *cs, DWORD spin);
IMPORT void WINAPI DeleteCriticalSection(CRITICAL_SECTION *cs);
IMPORT void WINAPI EnterCriticalSection(CRITICAL_SECTION *cs);
IMPORT void WINAPI LeaveCriticalSection(CRITICAL_SECTION *cs);
IMPORT void WINAPI Sleep(DWORD milliseconds);

static CRITICAL_SECTION section;
static HANDLE start;
static HANDLE done;
static volatile LONG stop;

static DWORD WINAPI waiter(LPVOID parameter) {
    (void)parameter;
    for (;;) {
        WaitForSingleObject(start, INFINITE);
        if (stop) {
            return 9;
        }
        EnterCriticalSection(&section);
        LeaveCriticalSection(&section);
        SetEvent(done);
    }
}

/* 持っている間に他のスレッドを一回待たせる。 */
static void contend(void) {
    EnterCriticalSection(&section);
    SetEvent(start);
    while (section.lock_count == -2) {
        Sleep(0);
    }
    LeaveCriticalSection(&section);
    WaitForSingleObject(done, INFINITE);
}

static void show(const char *name, DWORD round) {
    const DWORD *record = (const DWORD *)section.debug_info;
    put(name);
    put(" round=");
    put_hex(round);
    put(" spin=");
    put_hex(section.spin_count);
    put(" lock=");
    put_hex((DWORD)section.lock_count);
    put(" contention=");
    put_hex(section.debug_info == 0xFFFFFFFFu ? 0xFFFFFFFFu : record[5]);
    put("\r\n");
}

static void placed(const char *name, DWORD spin) {
    DWORD round;
    InitializeCriticalSection(&section);
    section.spin_count = spin;
    show(name, 0);
    for (round = 1; round <= 5; round++) {
        contend();
        show(name, round);
    }
    DeleteCriticalSection(&section);
}

void entry(void) {
    HANDLE thread;
    DWORD round;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("spinzero: start\r\n");
    start = CreateEventA(NULL, 0, 0, NULL);
    done = CreateEventA(NULL, 0, 0, NULL);
    thread = CreateThread(NULL, 0, waiter, NULL, 0, NULL);
    InitializeCriticalSection(&section);
    for (round = 1; round <= 2005; round++) {
        contend();
        if (round <= 2 || round >= 1997) {
            show("natural", round);
        }
    }
    DeleteCriticalSection(&section);
    placed("dynamic.three", 0x02000003u);
    placed("dynamic.zero", 0x02000000u);
    placed("dynamic.resource", 0x0A000002u);
    placed("dynamic.nodebug", 0x03000002u);
    placed("floor.dynamic", 0x02000066u);
    placed("floor.nodebug", 0x03000066u);
    placed("floor.resource", 0x0A000066u);
    placed("floor.fixed", 0x66u);
    InitializeCriticalSectionAndSpinCount(&section, 2);
    show("fixed.two", 0);
    for (round = 1; round <= 5; round++) {
        contend();
        show("fixed.two", round);
    }
    DeleteCriticalSection(&section);
    placed("fixed.zero", 0);
    stop = 1;
    SetEvent(start);
    line("waiter.done", WaitForSingleObject(thread, INFINITE));
    put("spinzero: end\r\n");
    ExitProcess(42);
}
