/*
 * 回る回数を渡すクリティカルセクションの初期化の縦断シナリオ (kernel32 の InitializeCriticalSectionAndSpinCount)。
 * MSVC 2005 以降の C のランタイムの起動 (ロックの表) と多くの体験版が呼ぶ。
 *
 * 回る回数ごとに、戻り値・最後のエラー・初期化した構造の欄 (DebugInfo・LockCount・RecursionCount・
 * OwningThread・LockSemaphore・SpinCount) を書く。続けて入る・抜けるが InitializeCriticalSection と同じに
 * 欄を変えるかを書く。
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

IMPORT BOOL WINAPI InitializeCriticalSectionAndSpinCount(CRITICAL_SECTION *cs, DWORD spin);
IMPORT void WINAPI DeleteCriticalSection(CRITICAL_SECTION *cs);
IMPORT void WINAPI EnterCriticalSection(CRITICAL_SECTION *cs);
IMPORT void WINAPI LeaveCriticalSection(CRITICAL_SECTION *cs);

#define MARK 1234u

static const DWORD spins[] = {0u, 1u, 4000u, 0x00FFFFFFu, 0x01000000u, 0x02000FA0u, 0x80000FA0u, 0xFFFFFFFFu};

static void one(DWORD spin) {
    CRITICAL_SECTION section;
    DWORD got, error;
    DWORD *words = (DWORD *)&section;
    int i;
    for (i = 0; i < 6; i++) {
        words[i] = 0xCCCCCCCCu;
    }
    SetLastError(MARK);
    got = (DWORD)InitializeCriticalSectionAndSpinCount(&section, spin);
    error = GetLastError();
    put("spin.");
    put_hex(spin);
    put(" returned=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put(" debug_info=");
    put_hex(section.debug_info);
    put(" lock_count=");
    put_hex(section.lock_count);
    put(" recursion_count=");
    put_hex(section.recursion_count);
    put(" owning_thread=");
    put_hex(section.owning_thread);
    put(" lock_semaphore=");
    put_hex(section.lock_semaphore);
    put(" spin_count=");
    put_hex(section.spin_count);
    put("\r\n");
    EnterCriticalSection(&section);
    put("spin.");
    put_hex(spin);
    put(" entered.lock_count=");
    put_hex(section.lock_count);
    put(" recursion_count=");
    put_hex(section.recursion_count);
    put(" owner_is_me=");
    put_hex((DWORD)(section.owning_thread == GetCurrentThreadId()));
    put(" spin_count=");
    put_hex(section.spin_count);
    put("\r\n");
    LeaveCriticalSection(&section);
    put("spin.");
    put_hex(spin);
    put(" left.lock_count=");
    put_hex(section.lock_count);
    put(" owning_thread=");
    put_hex(section.owning_thread);
    put("\r\n");
    DeleteCriticalSection(&section);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("spincount: start\r\n");
    for (i = 0; i < sizeof(spins) / sizeof(spins[0]); i++) {
        one(spins[i]);
    }
    put("spincount: end\r\n");
    ExitProcess(42);
}
