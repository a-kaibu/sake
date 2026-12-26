/* CPU の組と、組の CPU の数を尋ねる関数 (GetActiveProcessorGroupCount・GetMaximumProcessorGroupCount・
 * GetActiveProcessorCount・GetMaximumProcessorCount)。答えと、呼んだ後の最後のエラーを書く。 */
#include "out.h"

typedef unsigned short WORD16;
IMPORT WORD16 WINAPI GetActiveProcessorGroupCount(void);
IMPORT WORD16 WINAPI GetMaximumProcessorGroupCount(void);
IMPORT DWORD WINAPI GetActiveProcessorCount(DWORD group);
IMPORT DWORD WINAPI GetMaximumProcessorCount(DWORD group);

#define MARK 1234u

static void report(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

void entry(void) {
    static const DWORD GROUPS[] = {0, 1, 2, 0xFFFF, 0x10000, 0x1FFFF, 0xFFFE};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    report("groups.active", GetActiveProcessorGroupCount());
    report("groups.maximum", GetMaximumProcessorGroupCount());
    for (i = 0; i < sizeof GROUPS / sizeof GROUPS[0]; i++) {
        line("group", GROUPS[i]);
        report(" active", GetActiveProcessorCount(GROUPS[i]));
        report(" maximum", GetMaximumProcessorCount(GROUPS[i]));
    }
    ExitProcess(42);
}
