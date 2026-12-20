/*
 * 旗を渡すクリティカルセクションの初期化の縦断シナリオ (kernel32 の InitializeCriticalSectionEx)。
 * Visual C++ 2012 以降の C のランタイムの起動が kernelbase.dll から読み込んで呼ぶ。
 *
 * 回る回数と旗の組ごとに、戻り値・最後のエラー・初期化した構造の欄 (DebugInfo・LockCount・RecursionCount・
 * OwningThread・LockSemaphore・SpinCount) を書く。DebugInfo が 0 と 0xFFFFFFFF のどちらでもないときは
 * 指す先の Type と CriticalSection の欄 (構造へ戻る指し) を書く。続けて入る・抜けるで欄がどう変わるかを書く。
 */
#include "out.h"

typedef struct {
    unsigned short type;
    unsigned short creator_back_trace_index;
    void *critical_section;
} DEBUG_INFO;

typedef struct {
    DWORD debug_info;
    DWORD lock_count;
    DWORD recursion_count;
    DWORD owning_thread;
    DWORD lock_semaphore;
    DWORD spin_count;
} CRITICAL_SECTION;

IMPORT BOOL WINAPI InitializeCriticalSectionEx(CRITICAL_SECTION *cs, DWORD spin, DWORD flags);
IMPORT void WINAPI DeleteCriticalSection(CRITICAL_SECTION *cs);
IMPORT void WINAPI EnterCriticalSection(CRITICAL_SECTION *cs);
IMPORT void WINAPI LeaveCriticalSection(CRITICAL_SECTION *cs);

#define MARK 1234u

static const DWORD spins[] = {0u, 1u, 4000u, 0x00FFFFFFu, 0x01000000u, 0x80000FA0u, 0xFFFFFFFFu};
static const DWORD flags_list[] = {
    0u, 0x01000000u, 0x02000000u, 0x04000000u, 0x08000000u, 0x10000000u, 0x03000000u, 0x11000000u,
    0x00000001u, 0x00FFFFFFu, 0x20000000u, 0x40000000u, 0x80000000u,
};

static void fields(CRITICAL_SECTION *section) {
    put(" debug_info=");
    if (section->debug_info == 0u || section->debug_info == 0xFFFFFFFFu) {
        put_hex(section->debug_info);
    } else {
        DEBUG_INFO *info = (DEBUG_INFO *)section->debug_info;
        put("pointer type=");
        put_hex(info->type);
        put(" points_back=");
        put_hex((DWORD)(info->critical_section == (void *)section));
    }
    put(" lock_count=");
    put_hex(section->lock_count);
    put(" recursion_count=");
    put_hex(section->recursion_count);
    put(" owning_thread=");
    put_hex(section->owning_thread);
    put(" lock_semaphore=");
    put_hex(section->lock_semaphore);
    put(" spin_count=");
    put_hex(section->spin_count);
}

static void label(DWORD spin, DWORD flags) {
    put("spin.");
    put_hex(spin);
    put(".flags.");
    put_hex(flags);
}

static void one(DWORD spin, DWORD flags) {
    CRITICAL_SECTION section;
    DWORD got, error;
    DWORD *words = (DWORD *)&section;
    int i;
    for (i = 0; i < 6; i++) {
        words[i] = 0xCCCCCCCCu;
    }
    SetLastError(MARK);
    got = (DWORD)InitializeCriticalSectionEx(&section, spin, flags);
    error = GetLastError();
    label(spin, flags);
    put(" returned=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    if (got == 0u) {
        put(" words=");
        for (i = 0; i < 6; i++) {
            put_hex(words[i]);
            put(i == 5 ? "" : ",");
        }
        put("\r\n");
        return;
    }
    fields(&section);
    put("\r\n");
    EnterCriticalSection(&section);
    label(spin, flags);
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
    label(spin, flags);
    put(" left.lock_count=");
    put_hex(section.lock_count);
    put(" owning_thread=");
    put_hex(section.owning_thread);
    put("\r\n");
    DeleteCriticalSection(&section);
}

void entry(void) {
    DWORD i, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("critsecex: start\r\n");
    for (j = 0; j < sizeof(flags_list) / sizeof(flags_list[0]); j++) {
        for (i = 0; i < sizeof(spins) / sizeof(spins[0]); i++) {
            one(spins[i], flags_list[j]);
        }
    }
    put("critsecex: end\r\n");
    ExitProcess(42);
}
