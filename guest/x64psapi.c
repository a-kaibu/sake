/*
 * x64 の psapi の GetProcessMemoryInfo と EnumProcessModules。PROCESS_MEMORY_COUNTERS の大きさの欄と HMODULE は 8 バイト。
 *
 * - counters.<cb>: 答え、最後のエラー (前に 1234 にする)、書かれた cb の欄、書かれた最後の語の次。
 * - whole: EnumProcessModules の答え、要るバイト数が 8 の倍数か、初めのモジュールが実行ファイルか。
 * - one: 8 バイトの入れ物には一つだけ書き、二つ目に触らない。
 */
#include "out.h"

typedef struct {
    DWORD cb;
    DWORD faults;
    SIZE_T fields[9];
} COUNTERS;

IMPORT BOOL WINAPI GetProcessMemoryInfo(HANDLE process, COUNTERS *counters, DWORD cb);
IMPORT BOOL WINAPI EnumProcessModules(HANDLE process, HANDLE *modules, DWORD size, DWORD *needed);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);

#define CURRENT ((HANDLE)(__INTPTR_TYPE__)-1)

static HANDLE modules[400];

static void row(const char *name, DWORD result) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(error);
}

static void shape(const char *name, DWORD cb) {
    COUNTERS counters;
    DWORD *words = (DWORD *)&counters;
    DWORD i, written = 0;
    BOOL result;
    for (i = 0; i < sizeof counters / 4; i++) {
        words[i] = 0xCCCCCCCCu;
    }
    SetLastError(1234);
    result = GetProcessMemoryInfo(CURRENT, &counters, cb);
    row(name, (DWORD)result);
    for (i = 0; i < sizeof counters / 4; i++) {
        if (words[i] != 0xCCCCCCCCu) {
            written = i + 1;
        }
    }
    put(" cb=");
    put_hex(counters.cb);
    put(" words=");
    put_hex(written);
    put("\r\n");
}

void entry(void) {
    DWORD needed = 0, again = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64psapi: start\r\n");
    shape("counters.40", 40);
    shape("counters.72", 72);
    shape("counters.80", 80);
    SetLastError(1234);
    row("whole", (DWORD)EnumProcessModules(CURRENT, modules, sizeof modules, &needed));
    put(" aligned=");
    put_hex(needed % 8 == 0 && needed >= 24);
    put(" first=");
    put_hex(modules[0] == GetModuleHandleA(NULL));
    put("\r\n");
    modules[0] = NULL;
    modules[1] = (HANDLE)0xCCCCCCCCCCCCCCCCull;
    SetLastError(1234);
    row("one", (DWORD)EnumProcessModules(CURRENT, modules, 8, &again));
    put(" same_need=");
    put_hex(again == needed);
    put(" first=");
    put_hex(modules[0] == GetModuleHandleA(NULL));
    put(" second=");
    put_hex(modules[1] == (HANDLE)0xCCCCCCCCCCCCCCCCull);
    put("\r\n");
    ExitProcess(42);
}
