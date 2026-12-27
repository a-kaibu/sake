/*
 * DDEML の初期化、文字列ハンドル、相手のいない接続の戻り値と DdeGetLastError を書く。ハンドルの値は実行ごとに変わるので、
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

static void answer(const char *name, DWORD value) {
    line(name, value);
    line("dde", DdeGetLastError(instance));
}

static void query(HSZ string, DWORD capacity) {
    static char narrow[64];
    static WCHAR wide[64];
    int i;
    for (i = 0; i < 64; i++) {
        narrow[i] = '#';
        wide[i] = '#';
    }
    narrow[63] = 0;
    answer("a", DdeQueryStringA(instance, string, capacity == 0 ? NULL : narrow, capacity, ANSI));
    narrow[16] = 0;
    put(narrow);
    put("|\r\n");
    answer("w", DdeQueryStringW(instance, string, capacity == 0 ? NULL : wide, capacity, WIDE));
    for (i = 0; i < 16 && wide[i] != 0; i++) {
        narrow[i] = (char)wide[i];
    }
    narrow[i] = 0;
    put(narrow);
    put("|\r\n");
}

void entry(void) {
    DWORD other = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dde: start\r\n");

    answer("error.none", DdeGetLastError(0));
    answer("init.null", DdeInitializeA(NULL, (void *)callback, 0, 0));
    answer("init.nocallback", DdeInitializeA(&other, NULL, 0, 0));
    other = 0;
    answer("init.reserved", DdeInitializeA(&other, (void *)callback, 0, 1));
    answer("string.before", (DWORD)(DdeCreateStringHandleA(0, "x", ANSI) != NULL));
    answer("init", DdeInitializeA(&instance, (void *)callback, 0, 0));
    line("instance", (DWORD)(instance != 0));
    other = instance;
    answer("init.again", DdeInitializeA(&instance, (void *)callback, 0, 0));
    line("same.instance", (DWORD)(other == instance));

    HSZ first = DdeCreateStringHandleA(instance, "Sake.Service", ANSI);
    answer("create", (DWORD)(first != NULL));
    HSZ lower = DdeCreateStringHandleA(instance, "sake.service", ANSI);
    answer("create.lower", (DWORD)(lower == first));
    HSZ wide = DdeCreateStringHandleW(instance, (const WCHAR *)L"SAKE.SERVICE", WIDE);
    answer("create.wide", (DWORD)(wide == first));
    HSZ topic = DdeCreateStringHandleA(instance, "Topic", ANSI);
    answer("create.topic", (DWORD)(topic != NULL && topic != first));
    answer("create.default.codepage", (DWORD)(DdeCreateStringHandleA(instance, "Topic", 0) == topic));
    answer("create.bad.codepage", (DWORD)(DdeCreateStringHandleA(instance, "Other", 932) != NULL));
    answer("create.empty", (DWORD)(DdeCreateStringHandleA(instance, "", ANSI) != NULL));
    answer("create.null", (DWORD)(DdeCreateStringHandleA(instance, NULL, ANSI) != NULL));
    {
        static char long_text[300];
        int i;
        for (i = 0; i < 255; i++) {
            long_text[i] = 'a';
        }
        long_text[255] = 0;
        answer("create.255", (DWORD)(DdeCreateStringHandleA(instance, long_text, ANSI) != NULL));
        long_text[255] = 'a';
        long_text[256] = 0;
        answer("create.256", (DWORD)(DdeCreateStringHandleA(instance, long_text, ANSI) != NULL));
    }

    query(first, 0);
    query(first, 64);
    query(first, 5);
    query(first, 1);
    query(topic, 6);
    query(NULL, 64);

    answer("cmp.same", (DWORD)DdeCmpStringHandles(first, lower));
    answer("cmp.order", (DWORD)(DdeCmpStringHandles(first, topic) == -DdeCmpStringHandles(topic, first)));
    answer("cmp.null", (DWORD)DdeCmpStringHandles(NULL, first));
    answer("cmp.nulls", (DWORD)DdeCmpStringHandles(NULL, NULL));

    answer("keep", (DWORD)DdeKeepStringHandle(instance, topic));
    answer("free.topic", (DWORD)DdeFreeStringHandle(instance, topic));
    answer("free.topic", (DWORD)DdeFreeStringHandle(instance, topic));
    answer("free.topic", (DWORD)DdeFreeStringHandle(instance, topic));
    answer("freed.query", DdeQueryStringA(instance, topic, NULL, 0, ANSI));
    answer("keep.freed", (DWORD)DdeKeepStringHandle(instance, topic));
    answer("free.null", (DWORD)DdeFreeStringHandle(instance, NULL));
    answer("free.other.instance", (DWORD)DdeFreeStringHandle(instance + 1, first));

    SetLastError(MARK);
    answer("connect", (DWORD)(DdeConnect(instance, first, first, NULL) != NULL));
    answer("connect.null", (DWORD)(DdeConnect(instance, NULL, NULL, NULL) != NULL));
    answer("name.register", (DWORD)(DdeNameService(instance, first, NULL, 1) != NULL));
    answer("name.register.again", (DWORD)(DdeNameService(instance, first, NULL, 1) != NULL));
    answer("name.unregister", (DWORD)(DdeNameService(instance, first, NULL, 2) != NULL));
    answer("name.unknown", (DWORD)(DdeNameService(instance, topic, NULL, 2) != NULL));
    answer("name.none", (DWORD)(DdeNameService(instance, NULL, NULL, 2) != NULL));
    answer("name.filter.on", (DWORD)(DdeNameService(instance, NULL, NULL, 4) != NULL));
    answer("name.filter.off", (DWORD)(DdeNameService(instance, NULL, NULL, 8) != NULL));
    answer("name.bad", (DWORD)(DdeNameService(instance, first, NULL, 0) != NULL));

    line("uninit", (DWORD)DdeUninitialize(instance));
    line("error.after", DdeGetLastError(instance));
    line("uninit.again", (DWORD)DdeUninitialize(instance));
    line("string.after", (DWORD)(DdeCreateStringHandleA(instance, "x", ANSI) != NULL));
    instance = 0;
    answer("init.wide", DdeInitializeW(&instance, (void *)callback, 0, 0));
    line("uninit", (DWORD)DdeUninitialize(instance));
    ExitProcess(42);
}
