/*
 * DDEML の最後のエラーの持ち方と、二つの実体での文字列ハンドルを書く。ハンドルの値は実行ごとに変わるので、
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

static void errors(const char *name, DWORD value) {
    line(name, value);
    line("first", DdeGetLastError(instance));
    line("first.again", DdeGetLastError(instance));
    line("second", DdeGetLastError(second));
}

void entry(void) {
    char text[16];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dde2: start\r\n");
    line("init", DdeInitializeA(&instance, (void *)callback, 0, 0));
    line("init.second", DdeInitializeA(&second, (void *)callback, 0, 0));
    line("distinct", (DWORD)(instance != second));
    HSZ one = DdeCreateStringHandleA(instance, "one", ANSI);
    HSZ two = DdeCreateStringHandleA(instance, "two", ANSI);
    errors("bad.codepage", (DWORD)(DdeCreateStringHandleA(instance, "x", 932) != NULL));
    DdeCreateStringHandleA(instance, "x", 932);
    errors("then.success", (DWORD)(DdeCreateStringHandleA(instance, "three", ANSI) != NULL));
    DdeCreateStringHandleA(instance, "x", 932);
    errors("then.connect", (DWORD)(DdeConnect(instance, one, two, NULL) != NULL));
    errors("second.bad", (DWORD)(DdeCreateStringHandleA(second, "x", 932) != NULL));
    errors("bad.instance", (DWORD)(DdeCreateStringHandleA(0, "x", ANSI) != NULL));
    errors("cmp.one.two", (DWORD)DdeCmpStringHandles(one, two));
    errors("query.other", DdeQueryStringA(second, one, text, sizeof text, ANSI));
    errors("same.other", (DWORD)(DdeCreateStringHandleA(second, "one", ANSI) == one));
    errors("free.unknown", (DWORD)DdeFreeStringHandle(instance, (HSZ)(void *)0x12345));
    errors("query.unknown", DdeQueryStringA(instance, (HSZ)(void *)0x12345, text, sizeof text, ANSI));
    errors("query.unicode.page", DdeQueryStringA(instance, one, text, sizeof text, WIDE));
    errors("create.unicode.page", (DWORD)(DdeCreateStringHandleA(instance, "one", WIDE) != NULL));
    errors("create.wide.ansi.page", (DWORD)(DdeCreateStringHandleW(instance, (const WCHAR *)L"one", ANSI) != NULL));
    errors("connect.no.service", (DWORD)(DdeConnect(instance, two, one, NULL) != NULL));
    errors("uninit.second", (DWORD)DdeUninitialize(second));
    errors("query.after.second", DdeQueryStringA(instance, one, NULL, 0, ANSI));
    DdeUninitialize(instance);
    line("init", DdeInitializeA(&second, (void *)callback, 0, 0));
    line("reuse", DdeQueryStringA(second, one, NULL, 0, ANSI));
    ExitProcess(42);
}
