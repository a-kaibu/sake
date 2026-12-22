/*
 * PathRemoveFileSpecA が最後のエラーを変えた後の StrStrA と StrStrIA が、もう一度変えるかを問うゲスト。
 */
#include "out.h"

IMPORT char *WINAPI StrStrA(const char *text, const char *wanted);
IMPORT char *WINAPI StrStrIA(const char *text, const char *wanted);
IMPORT BOOL WINAPI PathRemoveFileSpecA(char *path);

#define MARK 1234u

static void answer(const char *name, BOOL found) {
    DWORD error = GetLastError();
    put(name);
    put(" found=");
    put_hex((DWORD)found);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

void entry(void) {
    static char path[8] = "a\\b";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    answer("PathRemoveFileSpecA", PathRemoveFileSpecA(path));
    answer("StrStrA", StrStrA("ab", "a") != NULL);
    answer("StrStrIA", StrStrIA("ab", "c") != NULL);
    ExitProcess(42);
}
