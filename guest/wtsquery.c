/*
 * 端末のセッションを尋ねる関数 (kernel32 の WTSGetActiveConsoleSessionId・ProcessIdToSessionId と、wtsapi32 の
 * WTSOpenServerA/W・WTSCloseServer・WTSEnumerateSessionsA/W・WTSQuerySessionInformationA/W・WTSFreeMemory) の縦断シナリオ。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned char BYTE;
typedef __UINTPTR_TYPE__ ULONG_PTR;

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT DWORD WINAPI WTSGetActiveConsoleSessionId(void);
IMPORT BOOL WINAPI ProcessIdToSessionId(DWORD process, DWORD *session);
IMPORT DWORD WINAPI GetCurrentProcessId(void);

#define MARK 1234u
#define CURRENT ((DWORD)-1)

typedef struct {
    DWORD id;
    char *name;
    DWORD state;
} SESSION;

typedef HANDLE(WINAPI *OPEN)(const void *name);
typedef void(WINAPI *CLOSE)(HANDLE server);
typedef BOOL(WINAPI *ENUMERATE)(HANDLE server, DWORD reserved, DWORD version, SESSION **sessions, DWORD *count);
typedef BOOL(WINAPI *QUERY)(HANDLE server, DWORD session, DWORD kind, BYTE **buffer, DWORD *bytes);
typedef void(WINAPI *RELEASE)(void *memory);

static CLOSE shut;
static ENUMERATE enumerate_a, enumerate_w;
static QUERY query_a, query_w;
static RELEASE release;

static void answer(DWORD result) {
    DWORD error = GetLastError();
    put(" result=");
    put_hex(result);
    put(" error=");
    put_hex(error);
}

static void bytes_of(const BYTE *data, DWORD many) {
    static const char DIGITS[] = "0123456789abcdef";
    DWORD i;
    put(" bytes=");
    for (i = 0; i < many && i < 220; i++) {
        char pair[3];
        pair[0] = DIGITS[data[i] >> 4];
        pair[1] = DIGITS[data[i] & 15];
        pair[2] = 0;
        put(pair);
    }
}

static void query(const char *form, QUERY ask, HANDLE server, DWORD session, DWORD kind) {
    BYTE *buffer = (BYTE *)(ULONG_PTR)0x5a5a5a5a;
    DWORD bytes = 0x5a5a5a5a;
    BOOL result;
    SetLastError(MARK);
    result = ask(server, session, kind, &buffer, &bytes);
    put(form);
    put(" session=");
    put_hex(session);
    put(" kind=");
    put_hex(kind);
    answer((DWORD)result);
    put(" size=");
    put_hex(bytes);
    if (result) {
        bytes_of(buffer, bytes);
        release(buffer);
    } else {
        put(" buffer=");
        put_hex((DWORD)(ULONG_PTR)buffer);
    }
    put("\r\n");
}

static void enumerate(const char *form, ENUMERATE ask, DWORD reserved, DWORD version) {
    SESSION *sessions = (SESSION *)(ULONG_PTR)0x5a5a5a5a;
    DWORD count = 0x5a5a5a5a, i;
    BOOL result;
    SetLastError(MARK);
    result = ask(NULL, reserved, version, &sessions, &count);
    put(form);
    put(" reserved=");
    put_hex(reserved);
    put(" version=");
    put_hex(version);
    answer((DWORD)result);
    put(" count=");
    put_hex(count);
    if (!result) {
        put(" sessions=");
        put_hex((DWORD)(ULONG_PTR)sessions);
        put("\r\n");
        return;
    }
    put("\r\n");
    for (i = 0; i < count; i++) {
        put("  id=");
        put_hex(sessions[i].id);
        put(" state=");
        put_hex(sessions[i].state);
        put(" after=");
        put_hex((DWORD)((BYTE *)sessions[i].name - (BYTE *)sessions));
        bytes_of((const BYTE *)sessions[i].name, 24);
        put("\r\n");
    }
    release(sessions);
}

static void *found(HANDLE module, const char *name) {
    void *address = GetProcAddress(module, name);
    if (address == NULL) {
        put("missing ");
        put(name);
        put("\r\n");
    }
    return address;
}

static void servers(const char *form, OPEN open, const void *name) {
    HANDLE server;
    SetLastError(MARK);
    server = open(name);
    put(form);
    answer(server == NULL ? 0 : 1);
    put("\r\n");
    if (server != NULL) {
        query("opened", query_w, server, CURRENT, 8);
        SetLastError(MARK);
        shut(server);
        put("close");
        answer(0);
        put("\r\n");
    }
}

void entry(void) {
    HANDLE module;
    OPEN open_a, open_w;
    DWORD own = 0x5a5a5a5a, kind, result;
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    SetLastError(MARK);
    result = WTSGetActiveConsoleSessionId();
    put("active");
    answer(result);
    put("\r\n");
    SetLastError(MARK);
    result = (DWORD)ProcessIdToSessionId(GetCurrentProcessId(), &own);
    put("own");
    answer(result);
    put(" session=");
    put_hex(own);
    put("\r\n");
    SetLastError(MARK);
    result = (DWORD)ProcessIdToSessionId(GetCurrentProcessId(), NULL);
    put("own.null");
    answer(result);
    put("\r\n");

    module = LoadLibraryA("wtsapi32.dll");
    open_a = (OPEN)found(module, "WTSOpenServerA");
    open_w = (OPEN)found(module, "WTSOpenServerW");
    shut = (CLOSE)found(module, "WTSCloseServer");
    enumerate_a = (ENUMERATE)found(module, "WTSEnumerateSessionsA");
    enumerate_w = (ENUMERATE)found(module, "WTSEnumerateSessionsW");
    query_a = (QUERY)found(module, "WTSQuerySessionInformationA");
    query_w = (QUERY)found(module, "WTSQuerySessionInformationW");
    release = (RELEASE)found(module, "WTSFreeMemory");

    enumerate("enumerate.a", enumerate_a, 0, 1);
    enumerate("enumerate.w", enumerate_w, 0, 1);
    enumerate("enumerate.w", enumerate_w, 1, 1);
    enumerate("enumerate.w", enumerate_w, 0, 2);
    for (kind = 0; kind <= 30; kind++) {
        query("a", query_a, NULL, CURRENT, kind);
        query("w", query_w, NULL, CURRENT, kind);
    }
    query("own", query_w, NULL, own, 4);
    query("zero", query_w, NULL, 0, 6);
    query("zero", query_w, NULL, 0, 5);
    query("absent", query_w, NULL, 12345, 4);
    query("absent", query_a, NULL, 12345, 100);

    SetLastError(MARK);
    release(NULL);
    put("free.null");
    answer(0);
    put("\r\n");
    SetLastError(MARK);
    shut(NULL);
    put("close.null");
    answer(0);
    put("\r\n");
    servers("open.a.null", open_a, NULL);
    servers("open.w.null", open_w, NULL);
    servers("open.w.local", open_w, L"localhost");
    servers("open.w.dot", open_w, L".");
    servers("open.w.absent", open_w, L"sake-no-such-server");
    ExitProcess(42);
}
