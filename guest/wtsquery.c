/*
 * 端末のセッションを尋ねる関数 (kernel32 の WTSGetActiveConsoleSessionId・ProcessIdToSessionId と、wtsapi32 の
 * WTSOpenServerA/W・WTSCloseServer・WTSEnumerateSessionsA/W・WTSQuerySessionInformationA/W・WTSFreeMemory) の縦断シナリオ。
 * 各呼び出しの前に最後のエラーを 1234 にする。機械ごとに違う値 (セッションの番号、利用者と機械の名前、時刻、リモート接続の
 * 待ち受け) は、同じかどうかに置き換えるか書かない。
 */
#include "out.h"

typedef unsigned char BYTE;
typedef __UINTPTR_TYPE__ ULONG_PTR;
typedef unsigned long long ULONGLONG;

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT DWORD WINAPI WTSGetActiveConsoleSessionId(void);
IMPORT BOOL WINAPI ProcessIdToSessionId(DWORD process, DWORD *session);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT BOOL WINAPI GetUserNameA(char *name, DWORD *size);
IMPORT BOOL WINAPI GetComputerNameExW(int format, unsigned short *name, DWORD *size);
IMPORT void WINAPI GetSystemTimeAsFileTime(ULONGLONG *time);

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
static DWORD own = 0x5a5a5a5a;
static char user[64], computer[64];
static unsigned short netbios[64];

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

static DWORD word_at(const BYTE *data, DWORD at) {
    return (DWORD)data[at] | (DWORD)data[at + 1] << 8 | (DWORD)data[at + 2] << 16 | (DWORD)data[at + 3] << 24;
}

static void flag(const char *name, int value) {
    put(" ");
    put(name);
    put(value ? "=1" : "=0");
}

static char folded(DWORD c) {
    return c >= 'A' && c <= 'Z' ? (char)(c + 32) : (char)c;
}

/* 幅 `unit` の文字列が `name` と大文字小文字を除いて同じか。 */
static int same(const BYTE *data, DWORD unit, const char *name) {
    DWORD i;
    for (i = 0;; i++) {
        DWORD c = unit == 2 ? (DWORD)data[2 * i] | (DWORD)data[2 * i + 1] << 8 : data[i];
        if (folded(c) != folded((BYTE)name[i]))
            return 0;
        if (c == 0)
            return 1;
    }
}

static void session_of(DWORD id) {
    put(" id=");
    if (id == own)
        put("own");
    else
        put_hex(id);
}

static void times(const BYTE *data, DWORD at, DWORD current) {
    ULONGLONG now;
    DWORD i;
    GetSystemTimeAsFileTime(&now);
    put(" times=");
    for (i = 0; i < 5; i++)
        put(word_at(data, at + 8 * i) == 0 && word_at(data, at + 8 * i + 4) == 0 ? "0" : "t");
    now -= (ULONGLONG)word_at(data, at + 8 * current) | (ULONGLONG)word_at(data, at + 8 * current + 4) << 32;
    flag("current", now < 600000000ull);
}

/* 0 でないバイトを位置と値で書く。 */
static void nonzero(const BYTE *data, DWORD many) {
    DWORD i;
    put(" nonzero=");
    for (i = 0; i < many; i++) {
        if (data[i] != 0) {
            put_hex(i);
            put(":");
            put_hex(data[i]);
            put(",");
        }
    }
}

static void value(const BYTE *data, DWORD bytes, DWORD kind, DWORD unit) {
    DWORD i;
    if (kind == 4) {
        session_of(word_at(data, 0));
    } else if (kind == 5) {
        flag("user", same(data, unit, user));
        flag("empty", data[0] == 0);
    } else if (kind == 7) {
        flag("computer", same(data, unit, computer));
        flag("empty", data[0] == 0);
    } else if (kind == 14) {
        put(" family=");
        put_hex(word_at(data, 0));
    } else if (kind == 24) {
        DWORD name = 32, domain = name + 32 * unit, account = domain + 17 * unit;
        DWORD stamps = (account + 21 * unit + 7) & ~7u;
        put(" state=");
        put_hex(word_at(data, 0));
        session_of(word_at(data, 4));
        for (i = 8; i < 32; i += 4) {
            put(" counter=");
            put_hex(word_at(data, i) != 0);
        }
        bytes_of(data + name, 8 * unit);
        flag("domain", same(data + domain, unit, computer));
        flag("user", same(data + account, unit, user));
        times(data, stamps, 4);
    } else if (kind == 25) {
        DWORD name = 20, account = name + 33 * unit, domain = account + 21 * unit;
        DWORD stamps = (domain + 18 * unit + 7) & ~7u;
        put(" level=");
        put_hex(word_at(data, 0));
        session_of(word_at(data, 8));
        put(" state=");
        put_hex(word_at(data, 12));
        put(" flags=");
        put_hex(word_at(data, 16));
        bytes_of(data + name, 8 * unit);
        flag("domain", same(data + domain, unit, computer));
        flag("user", same(data + account, unit, user));
        times(data, stamps, 4);
        for (i = stamps + 40; i + 4 <= bytes; i += 4) {
            put(" counter=");
            put_hex(word_at(data, i) != 0);
        }
    } else if (kind == 23 || kind == 26) {
        nonzero(data, bytes);
    } else if (kind != 30) {
        bytes_of(data, bytes);
    }
}

static void query(const char *form, QUERY ask, HANDLE server, DWORD session, DWORD kind, DWORD unit) {
    BYTE *buffer = (BYTE *)(ULONG_PTR)0x5a5a5a5a;
    DWORD bytes = 0x5a5a5a5a;
    BOOL result;
    SetLastError(MARK);
    result = ask(server, session, kind, &buffer, &bytes);
    put(form);
    if (session == CURRENT)
        put(" session=current");
    else
        session_of(session);
    put(" kind=");
    put_hex(kind);
    answer((DWORD)result);
    put(" size=");
    if ((kind == 5 || kind == 7) && result)
        put("name");
    else
        put_hex(bytes);
    if (result) {
        value(buffer, bytes, kind, unit);
        release(buffer);
    } else {
        put(" buffer=");
        put_hex((DWORD)(ULONG_PTR)buffer);
    }
    put("\r\n");
}

static void enumerate(const char *form, ENUMERATE ask, DWORD reserved, DWORD version, DWORD unit) {
    SESSION *sessions = (SESSION *)(ULONG_PTR)0x5a5a5a5a;
    DWORD count = 0x5a5a5a5a, i;
    const BYTE *next;
    int packed = 1;
    BOOL result;
    SetLastError(MARK);
    result = ask(NULL, reserved, version, &sessions, &count);
    put(form);
    put(" reserved=");
    put_hex(reserved);
    put(" version=");
    put_hex(version);
    answer((DWORD)result);
    if (!result) {
        put(" count=");
        put_hex(count);
        put(" sessions=");
        put_hex((DWORD)(ULONG_PTR)sessions);
        put("\r\n");
        return;
    }
    put("\r\n");
    next = (const BYTE *)(sessions + count);
    for (i = 0; i < count; i++) {
        const BYTE *name = (const BYTE *)sessions[i].name;
        DWORD length = 0;
        while (name[length * unit] != 0)
            length++;
        packed &= name == next;
        next = name + (length + 1) * unit;
        if (sessions[i].state == 6)
            continue;
        put(" ");
        session_of(sessions[i].id);
        put(" state=");
        put_hex(sessions[i].state);
        bytes_of(name, (length + 1) * unit);
        put("\r\n");
    }
    flag("packed", packed);
    put("\r\n");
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
        SESSION *sessions;
        DWORD count, result;
        query("opened", query_w, server, CURRENT, 8, 2);
        SetLastError(MARK);
        result = (DWORD)enumerate_w(server, 0, 1, &sessions, &count);
        put("opened.enumerate");
        answer(result);
        if (!result) {
            put(" count=");
            put_hex(count);
            put(" sessions=");
            put_hex((DWORD)(ULONG_PTR)sessions);
        }
        put("\r\n");
        if (result)
            release(sessions);
        SetLastError(MARK);
        shut(server);
        put("close");
        answer(0);
        put("\r\n");
    }
}

static const unsigned short *wide_computer(void) {
    static unsigned short name[64];
    DWORD i;
    for (i = 0; computer[i] != 0; i++)
        name[i] = (BYTE)computer[i];
    return name;
}

static void session_line(const char *form, DWORD process) {
    DWORD session = 0x5a5a5a5a, result;
    SetLastError(MARK);
    result = (DWORD)ProcessIdToSessionId(process, &session);
    put(form);
    answer(result);
    session_of(session);
    put("\r\n");
}

void entry(void) {
    HANDLE module;
    OPEN open_a, open_w;
    DWORD kind, result, size, i;
    BYTE *buffer;
    SESSION *sessions;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    size = sizeof user;
    GetUserNameA(user, &size);
    size = sizeof computer;
    /* ComputerNameNetBIOS (0)。名前は ASCII。 */
    GetComputerNameExW(0, netbios, &size);
    for (i = 0; netbios[i] != 0 && i < sizeof computer - 1; i++)
        computer[i] = (char)netbios[i];
    computer[i] = 0;

    SetLastError(MARK);
    result = (DWORD)ProcessIdToSessionId(GetCurrentProcessId(), &own);
    put("own");
    answer(result);
    flag("services", own == 0);
    put("\r\n");
    SetLastError(MARK);
    result = WTSGetActiveConsoleSessionId();
    put("active");
    put(" error=");
    put_hex(GetLastError());
    session_of(result);
    put("\r\n");
    session_line("pid.system", 4);
    session_line("pid.idle", 0);
    session_line("pid.absent", 0xfffffff0);
    session_line("pid.odd", GetCurrentProcessId() + 1);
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

    enumerate("enumerate.a", enumerate_a, 0, 1, 1);
    enumerate("enumerate.w", enumerate_w, 0, 1, 2);
    enumerate("enumerate.w", enumerate_w, 1, 1, 2);
    enumerate("enumerate.w", enumerate_w, 0, 2, 2);
    for (kind = 0; kind <= 30; kind++) {
        query("a", query_a, NULL, CURRENT, kind, 1);
        query("w", query_w, NULL, CURRENT, kind, 2);
    }
    query("own", query_w, NULL, own, 4, 2);
    query("own", query_w, NULL, own, 6, 2);
    query("current", query_w, NULL, CURRENT, 31, 2);
    query("current", query_w, NULL, CURRENT, 100, 2);
    for (kind = 0; kind <= 31; kind++)
        query("zero", query_w, NULL, 0, kind, 2);
    for (kind = 0; kind <= 31; kind++) {
        query("absent", query_a, NULL, 12345, kind, 1);
        query("absent", query_w, NULL, 12345, kind, 2);
    }
    query("absent", query_a, NULL, 12345, 100, 1);

    SetLastError(MARK);
    result = (DWORD)query_w(NULL, CURRENT, 4, NULL, &size);
    put("query.nobuffer");
    answer(result);
    put("\r\n");
    SetLastError(MARK);
    result = (DWORD)query_w(NULL, CURRENT, 4, &buffer, NULL);
    put("query.nosize");
    answer(result);
    put("\r\n");
    SetLastError(MARK);
    result = (DWORD)enumerate_w(NULL, 0, 1, NULL, &size);
    put("enumerate.nosessions");
    answer(result);
    put("\r\n");
    SetLastError(MARK);
    result = (DWORD)enumerate_w(NULL, 0, 1, &sessions, NULL);
    put("enumerate.nocount");
    answer(result);
    put("\r\n");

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
    servers("open.w.computer", open_w, wide_computer());
    servers("open.a.local", open_a, "localhost");
    servers("open.w.address", open_w, L"127.0.0.1");
    servers("open.w.upper", open_w, L"LocalHost");
    servers("open.w.empty", open_w, L"");
    ExitProcess(42);
}
