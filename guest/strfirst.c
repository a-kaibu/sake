/*
 * StrRStrIW が、プロセスで初めて字を比べる準備 (最後のエラーを 0 にする) をどこで行うかを問うゲスト。空の探す側、空の
 * 探される側、初めを指す終わりの順に、まだ一度も比べていないプロセスで呼び、最後に一致しない字を比べる。
 */
#include "out.h"

typedef unsigned short U;
IMPORT U *WINAPI StrRStrIW(const U *text, const U *last, const U *wanted);

#define MARK 1234u

static void value(const char *name, DWORD number) {
    put(" ");
    put(name);
    put("=");
    put_hex(number);
}

static void ask(const char *name, const U *text, const U *last, const U *wanted) {
    const U *place;
    SetLastError(MARK);
    place = StrRStrIW(text, last, wanted);
    {
        DWORD error = GetLastError();
        put(name);
        value("found", place != NULL);
        value("error", error);
        put("\r\n");
    }
}

void entry(void) {
    static const U NOTHING[] = {0};
    static const U A[] = {'a', 0};
    static const U B[] = {'b', 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    ask("text.empty", NOTHING, NULL, A);
    ask("last.start", A, A, A);
    ask("wanted.empty", A, NULL, NOTHING);
    ask("different", A, NULL, B);
    ask("different.again", A, NULL, B);
    ExitProcess(42);
}
