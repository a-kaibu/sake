/*
 * rpcrt4 の、プロセスで最初の呼び出し FIRST だけが起こす初期化の跡。
 *
 * rpcrt4 は、要る関数が初めて呼ばれたときに自分を初期化し、最後のエラーを変える。FIRST を二度呼び、続けて必ず初期化する UuidToStringA を
 * 呼んで、答えと、変わった最後のエラー (`!<値>`) を書く。FIRST が初期化しなければ、UuidToStringA の行に跡が出る。
 */
#include "row.h"

typedef unsigned short WCHAR;
typedef struct {
    DWORD words[4];
} ID;

IMPORT long WINAPI UuidCreate(ID *id);
IMPORT long WINAPI UuidFromStringA(const char *text, ID *id);
IMPORT long WINAPI UuidFromStringW(const WCHAR *text, ID *id);
IMPORT long WINAPI UuidToStringA(const ID *id, char **text);
IMPORT long WINAPI UuidToStringW(const ID *id, WCHAR **text);

static void result(const char *label, long got) {
    DWORD error = GetLastError();
    add_text(label);
    add_text("=");
    add_number((DWORD)got);
    add_error(error);
    finish();
    SetLastError(MARK);
}

static ID id;
/* UuidToStringW の答えの置き場 (uuidunits.c だけが使う)。 */
WCHAR *units;

void entry(void) {
    char *text = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("uuidstart: start\r\n");
    SetLastError(MARK);
    result("first", FIRST);
    result("again", FIRST);
    result("text", UuidToStringA(&id, &text));
    result("text.again", UuidToStringA(&id, &text));
    put("uuidstart: end\r\n");
    ExitProcess(42);
}
