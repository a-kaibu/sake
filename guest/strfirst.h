/*
 * shlwapi の文字列の関数がプロセスで初めての準備で最後のエラーを変える所を問う枠 (guest/strfirsta.c など、一つの順が一つの
 * プロセス)。各ファイルは呼び出しの順 `ask` だけを書く。どの呼び出しも前に最後のエラーを 1234 にする。
 */
#ifndef SAKE_GUEST_STRFIRST_H
#define SAKE_GUEST_STRFIRST_H

#include "out.h"

typedef unsigned short U;
IMPORT char *WINAPI StrStrA(const char *text, const char *wanted);
IMPORT char *WINAPI StrStrIA(const char *text, const char *wanted);
IMPORT char *WINAPI StrRStrIA(const char *text, const char *last, const char *wanted);
IMPORT U *WINAPI StrStrW(const U *text, const U *wanted);
IMPORT BOOL WINAPI PathRemoveFileSpecA(char *path);
IMPORT BOOL WINAPI PathRemoveFileSpecW(U *path);

#define MARK 1234u

static char ansi_path[8] = "a\\b";
static U wide_path[8] = {'a', '\\', 'b', 0};
static const U WIDE[] = {'a', 'b', 0};
static const U WIDE_B[] = {'b', 0};
static const U WIDE_C[] = {'c', 0};
static const U WIDE_NOTHING[] = {0};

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

static void ask(void);

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    ask();
    ExitProcess(42);
}

#define ASK_ANSI(name, text, wanted) answer(name, StrStrA(text, wanted) != NULL)
#define ASK_FOLDED(name, text, wanted) answer(name, StrStrIA(text, wanted) != NULL)
#define ASK_LAST(name, text, wanted) answer(name, StrRStrIA(text, NULL, wanted) != NULL)
#define ASK_WIDE() answer("StrStrW", StrStrW(WIDE, WIDE_B) != NULL)
#define ASK_PATH() answer("PathRemoveFileSpecA", PathRemoveFileSpecA(ansi_path))
#define ASK_WIDE_PATH() answer("PathRemoveFileSpecW", PathRemoveFileSpecW(wide_path))

#endif
