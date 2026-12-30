/*
 * x64 の avrt の AvSetMmThreadCharacteristicsA・AvRevertMmThreadCharacteristics。各行は答え (0 かどうか)、番号の置き場、
 * 最後のエラー (前に 1234 にする)。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HANDLE(WINAPI *SET)(LPCSTR name, DWORD *index);
typedef BOOL(WINAPI *REVERT)(HANDLE task);

static void row(const char *name, DWORD result, DWORD index) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(result);
    put(" index=");
    put_hex(index);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(1234);
}

void entry(void) {
    HANDLE library, task;
    SET set;
    REVERT revert;
    DWORD index = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64avrtset: start\r\n");
    library = LoadLibraryA("avrt.dll");
    set = (SET)GetProcAddress(library, "AvSetMmThreadCharacteristicsA");
    revert = (REVERT)GetProcAddress(library, "AvRevertMmThreadCharacteristics");
    SetLastError(1234);
    task = set("Pro Audio", &index);
    row("set", task != NULL, index != 0);
    row("revert", (DWORD)revert(task), 0);
    row("revert.again", (DWORD)revert(task), 0);
    index = 0;
    task = set("sake no such task", &index);
    row("set.missing", task != NULL, index);
    put("x64avrtset: exit\r\n");
    ExitProcess(42);
}
