/*
 * 数の多いクリティカルセクションと、回る回数を固定したセクションの待ち (kernel32)。
 *
 * - many: 12000 個を InitializeCriticalSectionAndSpinCount (4000) で初期化し、全てに入って抜け、その中の二つで
 *   他のスレッドを待たせる。BGI のゲームは起動で 1 万個を超えるセクションを作る (待つのはその中の少しだけ)。
 * - contend.<名前>: 初期化の仕方ごとに、待たせる前・一度待たせた後・二度待たせた後の欄を書く。DebugInfo は記録を
 *   指すなら番地の代わりに記録の欄を書く。回る回数を固定した SpinCount が待ちで変わるかと、NO_DEBUG_INFO の
 *   セクションに記録が付くかを測る。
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
IMPORT BOOL WINAPI InitializeCriticalSectionAndSpinCount(CRITICAL_SECTION *cs, DWORD spin);
IMPORT BOOL WINAPI InitializeCriticalSectionEx(CRITICAL_SECTION *cs, DWORD spin, DWORD flags);
IMPORT void WINAPI DeleteCriticalSection(CRITICAL_SECTION *cs);
IMPORT void WINAPI EnterCriticalSection(CRITICAL_SECTION *cs);
IMPORT void WINAPI LeaveCriticalSection(CRITICAL_SECTION *cs);

#define MANY 12000u
#define NO_DEBUG_INFO_FLAG 0x01000000u

static CRITICAL_SECTION many[MANY];
static CRITICAL_SECTION section;
static CRITICAL_SECTION *target;
static HANDLE started;

static DWORD WINAPI waiter(LPVOID parameter) {
    (void)parameter;
    SetEvent(started);
    EnterCriticalSection(target);
    LeaveCriticalSection(target);
    return 9;
}

/* 呼んだスレッドが持つ間に他のスレッドを待たせ、抜けて終わらせる。 */
static void contend(CRITICAL_SECTION *cs, const char *name) {
    HANDLE thread;
    DWORD code = 0;
    target = cs;
    EnterCriticalSection(cs);
    thread = CreateThread(NULL, 0, waiter, NULL, 0, NULL);
    WaitForSingleObject(started, INFINITE);
    put(name);
    line(".blocked", WaitForSingleObject(thread, 200));
    put(name);
    line(".blocked.lock_count", cs->lock_count);
    LeaveCriticalSection(cs);
    WaitForSingleObject(thread, INFINITE);
    GetExitCodeThread(thread, &code);
    put(name);
    line(".code", code);
    CloseHandle(thread);
}

static void fields(const char *name, const char *when) {
    const DWORD *record = (const DWORD *)section.debug_info;
    put("contend.");
    put(name);
    put(when);
    put(" debug=");
    if (section.debug_info == 0 || section.debug_info == 0xFFFFFFFFu) {
        put_hex(section.debug_info);
    } else {
        put("record,type=");
        put_hex(record[0] & 0xFFFFu);
        put(",own=");
        put_hex(record[1] == (DWORD)&section);
        put(",entry=");
        put_hex(record[4]);
        put(",contention=");
        put_hex(record[5]);
        put(",flags=");
        put_hex(record[6]);
    }
    put(" lock=");
    put_hex(section.lock_count);
    put(" recursion=");
    put_hex(section.recursion_count);
    put(" owner=");
    put_hex(section.owning_thread);
    put(" semaphore=");
    put_hex(section.lock_semaphore);
    put(" spin=");
    put_hex(section.spin_count);
    put("\r\n");
}

static void twice(const char *name) {
    fields(name, ".made");
    contend(&section, name);
    fields(name, ".once");
    contend(&section, name);
    fields(name, ".twice");
    DeleteCriticalSection(&section);
    fields(name, ".deleted");
}

void entry(void) {
    DWORD i;
    DWORD made = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("secmany: start\r\n");
    started = CreateEventA(NULL, 0, 0, NULL);

    for (i = 0; i < MANY; i++) {
        made += InitializeCriticalSectionAndSpinCount(&many[i], 4000u) != 0;
    }
    line("many.made", made);
    for (i = 0; i < MANY; i++) {
        EnterCriticalSection(&many[i]);
        LeaveCriticalSection(&many[i]);
    }
    contend(&many[0], "many.first");
    contend(&many[MANY - 1u], "many.last");
    made = 0;
    for (i = 0; i < MANY; i++) {
        DeleteCriticalSection(&many[i]);
        made += many[i].debug_info == 0 && many[i].spin_count == 0;
    }
    line("many.deleted", made);

    InitializeCriticalSection(&section);
    twice("plain");
    InitializeCriticalSectionAndSpinCount(&section, 4000u);
    twice("fixed4000");
    InitializeCriticalSectionAndSpinCount(&section, 1u);
    twice("fixed1");
    InitializeCriticalSectionEx(&section, 0u, NO_DEBUG_INFO_FLAG);
    twice("ex.dynamic.nodebug");
    InitializeCriticalSectionEx(&section, 4000u, NO_DEBUG_INFO_FLAG);
    twice("ex.fixed.nodebug");
    CloseHandle(started);
    put("secmany: exit\r\n");
    ExitProcess(42);
}
