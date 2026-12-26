/* プロセスで初めての VerLanguageName が W のときの、最後のエラー。 */
#include "out.h"

IMPORT DWORD WINAPI VerLanguageNameA(DWORD id, char *name, DWORD size);
IMPORT DWORD WINAPI VerLanguageNameW(DWORD id, unsigned short *name, DWORD size);

static char narrow[64];
static unsigned short wide[64];

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("verlangfirst\r\n");
    SetLastError(1234);
    line("w", VerLanguageNameW(0x0409, wide, 64));
    line("w.error", GetLastError());
    SetLastError(1234);
    line("a", VerLanguageNameA(0x0409, narrow, 64));
    line("a.error", GetLastError());
    SetLastError(1234);
    line("w.again", VerLanguageNameW(0x0411, wide, 64));
    line("w.again.error", GetLastError());
    put("verlangfirst: end\r\n");
    ExitProcess(42);
}
