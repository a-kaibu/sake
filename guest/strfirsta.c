/*
 * プロセスで初めて字を比べるのが StrStrA のとき、最後のエラーがどの呼び出しで変わるかを問うゲスト (英語版は 14007、日本語版は 0 に
 * なる、guest/strgrid.golden と strgrid.ja-golden の sa1 の行)。
 */
#include "out.h"

typedef unsigned short U;
IMPORT char *WINAPI StrStrA(const char *text, const char *wanted);
IMPORT char *WINAPI StrStrIA(const char *text, const char *wanted);
IMPORT char *WINAPI StrRStrIA(const char *text, const char *last, const char *wanted);
IMPORT U *WINAPI StrStrW(const U *text, const U *wanted);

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
    static const U WIDE[] = {'a', 'b', 0};
    static const U WIDE_B[] = {'b', 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    answer("StrStrA.missing", StrStrA("ab", "c") != NULL);
    answer("StrStrA", StrStrA("ab", "b") != NULL);
    answer("StrStrIA", StrStrIA("ab", "b") != NULL);
    answer("StrRStrIA", StrRStrIA("ab", NULL, "b") != NULL);
    answer("StrStrW", StrStrW(WIDE, WIDE_B) != NULL);
    ExitProcess(42);
}
