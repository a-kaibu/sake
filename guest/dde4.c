/*
 * DDEML の実体を終わらせたときの文字列ハンドルと、終わった実体を指す呼び出しを書く。ハンドルの値は実行ごとに変わるので、
 * 同じかどうかだけを書く。
 */
#include "out.h"

typedef unsigned int UINT;
typedef unsigned short WCHAR;
typedef void *HSZ;
typedef void *HCONV;
typedef HANDLE HDDEDATA;

IMPORT UINT WINAPI DdeInitializeA(DWORD *instance, void *callback, DWORD filter, DWORD reserved);
IMPORT UINT WINAPI DdeInitializeW(DWORD *instance, void *callback, DWORD filter, DWORD reserved);
IMPORT BOOL WINAPI DdeUninitialize(DWORD instance);
IMPORT UINT WINAPI DdeGetLastError(DWORD instance);
IMPORT HSZ WINAPI DdeCreateStringHandleA(DWORD instance, const char *text, int codepage);
IMPORT HSZ WINAPI DdeCreateStringHandleW(DWORD instance, const WCHAR *text, int codepage);
IMPORT DWORD WINAPI DdeQueryStringA(DWORD instance, HSZ string, char *out_text, DWORD capacity, int codepage);
IMPORT DWORD WINAPI DdeQueryStringW(DWORD instance, HSZ string, WCHAR *out_text, DWORD capacity, int codepage);
IMPORT BOOL WINAPI DdeFreeStringHandle(DWORD instance, HSZ string);
IMPORT BOOL WINAPI DdeKeepStringHandle(DWORD instance, HSZ string);
IMPORT int WINAPI DdeCmpStringHandles(HSZ one, HSZ other);
IMPORT HCONV WINAPI DdeConnect(DWORD instance, HSZ service, HSZ topic, void *context);
IMPORT HDDEDATA WINAPI DdeNameService(DWORD instance, HSZ service, HSZ reserved, UINT command);

#define ANSI 1004
#define WIDE 1200
#define MARK 1234u

static HDDEDATA WINAPI callback(UINT type, UINT format, HCONV conv, HSZ one, HSZ other, HDDEDATA data, DWORD first, DWORD second) {
    (void)type;
    (void)format;
    (void)conv;
    (void)one;
    (void)other;
    (void)data;
    (void)first;
    (void)second;
    return 0;
}

static DWORD instance, second;

static void length_of(const char *name, HSZ string) {
    line(name, DdeQueryStringA(instance, string, NULL, 0, ANSI));
}

static void answer(const char *name, DWORD value) {
    line(name, value);
    line("dde", DdeGetLastError(instance));
}

void entry(void) {
    DWORD dead;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dde4: start\r\n");
    line("init", DdeInitializeA(&instance, (void *)callback, 0, 0));
    line("init.second", DdeInitializeA(&second, (void *)callback, 0, 0));
    HSZ mine = DdeCreateStringHandleA(instance, "mine", ANSI);
    HSZ theirs = DdeCreateStringHandleA(second, "theirs", ANSI);
    HSZ both = DdeCreateStringHandleA(instance, "both", ANSI);
    DdeCreateStringHandleA(second, "both", ANSI);
    HSZ kept = DdeCreateStringHandleA(instance, "kept", ANSI);
    DdeKeepStringHandle(second, kept);
    dead = second;
    line("uninit.second", (DWORD)DdeUninitialize(second));
    length_of("mine", mine);
    length_of("theirs", theirs);
    length_of("both", both);
    length_of("kept", kept);
    answer("free.dead.instance", (DWORD)DdeFreeStringHandle(dead, mine));
    answer("keep.dead.instance", (DWORD)DdeKeepStringHandle(dead, mine));
    answer("query.dead.instance", DdeQueryStringA(dead, mine, NULL, 0, ANSI));
    answer("connect.dead.instance", (DWORD)(DdeConnect(dead, mine, mine, NULL) != NULL));
    answer("name.dead.instance", (DWORD)(DdeNameService(dead, mine, NULL, 1) != NULL));
    answer("uninit.dead.instance", (DWORD)DdeUninitialize(dead));
    length_of("mine", mine);
    HSZ again = DdeCreateStringHandleA(instance, "theirs", ANSI);
    line("cmp.kept.again", (DWORD)DdeCmpStringHandles(again, kept));
    DdeFreeStringHandle(instance, mine);
    HSZ later = DdeCreateStringHandleA(instance, "later", ANSI);
    line("cmp.later.kept", (DWORD)DdeCmpStringHandles(later, kept));
    line("cmp.later.both", (DWORD)DdeCmpStringHandles(later, both));
    DdeUninitialize(instance);
    instance = 0;
    line("init", DdeInitializeA(&instance, (void *)callback, 0, 0));
    length_of("kept", kept);
    length_of("both", both);
    ExitProcess(42);
}
