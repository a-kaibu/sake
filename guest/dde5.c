/*
 * DDEML の呼び出しが最後のエラーと、最初の GetSystemMetrics の準備をどう変えるかを書く。ハンドルの値は実行ごとに変わるので、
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

IMPORT int WINAPI GetSystemMetrics(int index);

#define SHOW(name, call)                  \
    do {                                  \
        SetLastError(MARK);               \
        line(name, (DWORD)(call));        \
        line("error", GetLastError());    \
    } while (0)

void entry(void) {
    DWORD instance = 0, other = 0;
    char text[16];
    HSZ one;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dde5: start\r\n");
    SHOW("init", DdeInitializeA(&instance, (void *)callback, 0, 0));
    SHOW("create", (one = DdeCreateStringHandleA(instance, "one", ANSI)) != NULL);
    SHOW("query", DdeQueryStringA(instance, one, text, sizeof text, ANSI));
    SHOW("keep", DdeKeepStringHandle(instance, one));
    SHOW("cmp", DdeCmpStringHandles(one, one));
    SHOW("free", DdeFreeStringHandle(instance, one));
    SHOW("bad", DdeCreateStringHandleA(instance, "x", 932) != NULL);
    SHOW("name", DdeNameService(instance, one, NULL, 1) != NULL);
    SHOW("lasterror", DdeGetLastError(instance));
    SHOW("screen", GetSystemMetrics(0) > 0);
    SHOW("size", GetSystemMetrics(30) > 0);
    SHOW("connect", DdeConnect(instance, one, one, NULL) != NULL);
    SHOW("init.same", DdeInitializeA(&instance, (void *)callback, 0, 0));
    SHOW("init.second", DdeInitializeA(&other, (void *)callback, 0, 0));
    SHOW("connect.again", DdeConnect(instance, one, one, NULL) != NULL);
    SHOW("connect.dead", DdeConnect(0, one, one, NULL) != NULL);
    SHOW("uninit.second", DdeUninitialize(other));
    SHOW("uninit", DdeUninitialize(instance));
    SHOW("uninit.again", DdeUninitialize(instance));
    SHOW("init.bad", DdeInitializeA(&instance, (void *)callback, 0, 0));
    instance = 0;
    SHOW("init.after", DdeInitializeA(&instance, (void *)callback, 0, 0));
    ExitProcess(42);
}
