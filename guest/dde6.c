/*
 * DDEML の扱わない文字コードの DdeQueryString を書く。ハンドルの値は実行ごとに変わるので、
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

static DWORD instance;

static void probe(const char *text, DWORD room, int codepage) {
    static unsigned char buffer[80];
    HSZ string = DdeCreateStringHandleA(instance, text, ANSI);
    int i;
    for (i = 0; i < 80; i++) {
        buffer[i] = '#';
    }
    line("got", DdeQueryStringA(instance, string, (char *)buffer, room, codepage));
    put("bytes");
    for (i = 0; i < 48; i += 4) {
        put(" ");
        put_hex(buffer[i] | (buffer[i + 1] << 8) | (buffer[i + 2] << 16) | ((DWORD)buffer[i + 3] << 24));
    }
    put("\r\n");
    line("asked", DdeQueryStringA(instance, string, NULL, 0, codepage));
    line("dde", DdeGetLastError(instance));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dde6: start\r\n");
    line("init", DdeInitializeA(&instance, (void *)callback, 0, 0));
    probe("a", 40, 1252);
    probe("abcdefgh", 40, 1252);
    probe("abcdefghijklmnopqrst", 40, 1252);
    probe("abcdefgh", 4, 1252);
    probe("abcdefgh", 4, 932);
    ExitProcess(42);
}
