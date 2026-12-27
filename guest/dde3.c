/*
 * DDEML の文字コードの指定と、実体をまたぐ文字列ハンドルの解放を書く。ハンドルの値は実行ごとに変わるので、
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

static void bytes(const char *name, const unsigned char *data) {
    int i;
    put(name);
    for (i = 0; i < 12; i++) {
        put(" ");
        put_hex(data[i]);
    }
    put("\r\n");
}

static void page(int codepage) {
    static unsigned char buffer[32];
    HSZ string;
    int i;
    DWORD got;
    line("page", (DWORD)codepage);
    string = DdeCreateStringHandleA(instance, "Ab", codepage);
    line("create.a", (DWORD)(string != NULL));
    line("dde", DdeGetLastError(instance));
    for (i = 0; i < 32; i++) {
        buffer[i] = '#';
    }
    got = DdeQueryStringA(instance, string, (char *)buffer, 12, ANSI);
    line("text", got);
    bytes("stored", buffer);
    for (i = 0; i < 32; i++) {
        buffer[i] = '#';
    }
    got = DdeQueryStringA(instance, DdeCreateStringHandleA(instance, "Cd", ANSI), (char *)buffer, 12, codepage);
    line("query.a", got);
    line("dde", DdeGetLastError(instance));
    bytes("bytes", buffer);
    for (i = 0; i < 32; i++) {
        buffer[i] = '#';
    }
    string = DdeCreateStringHandleW(instance, (const WCHAR *)L"Ef", codepage);
    line("create.w", (DWORD)(string != NULL));
    line("dde", DdeGetLastError(instance));
    got = DdeQueryStringW(instance, DdeCreateStringHandleA(instance, "Gh", ANSI), (WCHAR *)buffer, 6, codepage);
    line("query.w", got);
    line("dde", DdeGetLastError(instance));
    bytes("bytes", buffer);
}

void entry(void) {
    static const int pages[7] = {0, 1004, 1200, 1252, 65001, 437, 1};
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dde3: start\r\n");
    line("init", DdeInitializeA(&instance, (void *)callback, 0, 0));
    line("init.second", DdeInitializeA(&second, (void *)callback, 0, 0));
    for (i = 0; i < 7; i++) {
        page(pages[i]);
    }
    HSZ shared = DdeCreateStringHandleA(instance, "shared", ANSI);
    line("free.foreign", (DWORD)DdeFreeStringHandle(second, shared));
    line("dde", DdeGetLastError(second));
    line("query.after", DdeQueryStringA(instance, shared, NULL, 0, ANSI));
    line("keep.foreign", (DWORD)DdeKeepStringHandle(second, shared));
    line("free.own", (DWORD)DdeFreeStringHandle(instance, shared));
    line("query.after", DdeQueryStringA(instance, shared, NULL, 0, ANSI));
    line("free.again", (DWORD)DdeFreeStringHandle(instance, shared));
    line("dde", DdeGetLastError(instance));
    ExitProcess(42);
}
