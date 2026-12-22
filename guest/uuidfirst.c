/*
 * rpcrt4 の、プロセスで最初の呼び出しだけが起こす初期化の跡。
 *
 * rpcrt4 は、要る関数が初めて呼ばれたときに自分を初期化し、最後のエラーを変える。初期化しない関数から順に一度ずつ呼び、答えと、変わった
 * 最後のエラー (`!<値>`) を書く。UuidCreateSequential が最初のときは guest/uuidload.c。
 */
#include "row.h"

typedef struct {
    DWORD words[4];
} ID;

IMPORT long WINAPI RpcStringFreeA(char **text);
IMPORT long WINAPI UuidCreate(ID *id);
IMPORT long WINAPI UuidCreateNil(ID *id);
IMPORT int WINAPI UuidEqual(ID *left, ID *right, long *status);
IMPORT long WINAPI UuidFromStringA(const char *text, ID *id);
IMPORT int WINAPI UuidIsNil(ID *id, long *status);
IMPORT long WINAPI UuidToStringA(const ID *id, char **text);

static void result(const char *label, long got) {
    DWORD error = GetLastError();
    add_text(label);
    add_text("=");
    add_number((DWORD)got);
    add_error(error);
    finish();
    SetLastError(MARK);
}

void entry(void) {
    ID id;
    char *text = NULL;
    long status;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("uuidfirst: start\r\n");
    SetLastError(MARK);
    result("nil", UuidCreateNil(&id));
    result("isnil", UuidIsNil(&id, &status));
    result("equal", UuidEqual(&id, &id, &status));
    result("from", UuidFromStringA("01234567-89ab-cdef-0123-456789abcdef", &id));
    result("from.bad", UuidFromStringA("0", &id));
    result("free.null", RpcStringFreeA(&text));
    result("create", UuidCreate(&id));
    result("create.again", UuidCreate(&id));
    result("text", UuidToStringA(&id, &text));
    result("free", RpcStringFreeA(&text));
    result("text.again", UuidToStringA(&id, &text));
    put("uuidfirst: end\r\n");
    ExitProcess(42);
}
