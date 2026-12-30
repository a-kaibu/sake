/* InternetOpen・InternetConnect・HttpOpenRequest・InternetCloseHandle・HttpAddRequestHeaders・HttpQueryInfo
 * (送る前)・InternetSetOption・InternetQueryOption の答え。通信はしない。ハンドルの値は書かない。 */
#include "row.h"

typedef __UINTPTR_TYPE__ DWORD_PTR;

IMPORT void *WINAPI InternetOpenA(const char *agent, DWORD type, const char *proxy, const char *bypass, DWORD flags);
IMPORT void *WINAPI InternetConnectA(void *net, const char *host, DWORD port, const char *user, const char *password, DWORD service, DWORD flags, DWORD_PTR context);
IMPORT void *WINAPI HttpOpenRequestA(void *connection, const char *verb, const char *path, const char *version, const char *referrer, const char **accept, DWORD flags, DWORD_PTR context);
IMPORT BOOL WINAPI HttpAddRequestHeadersA(void *request, const char *headers, DWORD length, DWORD modifiers);
IMPORT BOOL WINAPI HttpQueryInfoA(void *request, DWORD info, void *buffer, DWORD *length, DWORD *index);
IMPORT BOOL WINAPI InternetCloseHandle(void *handle);
IMPORT BOOL WINAPI InternetSetOptionA(void *handle, DWORD option, void *buffer, DWORD length);
IMPORT BOOL WINAPI InternetQueryOptionA(void *handle, DWORD option, void *buffer, DWORD *length);

static char text[2048];

static void mark(const char *name, void *handle) {
    DWORD error = GetLastError();
    add_text(name);
    add('=');
    add_number(handle != NULL);
    add_error(error);
    finish();
}

static void result(const char *name, BOOL ok) {
    DWORD error = GetLastError();
    add_text(name);
    add('=');
    add_number((DWORD)ok);
    add_error(error);
    finish();
}

static void *opened(const char *name, const char *agent, DWORD type, const char *proxy, const char *bypass, DWORD flags) {
    SetLastError(MARK);
    void *net = InternetOpenA(agent, type, proxy, bypass, flags);
    mark(name, net);
    return net;
}

static void *connected(const char *name, void *net, const char *host, DWORD port, const char *user, const char *password, DWORD service) {
    SetLastError(MARK);
    void *connection = InternetConnectA(net, host, port, user, password, service, 0, 0);
    mark(name, connection);
    return connection;
}

static void *requested(const char *name, void *connection, const char *verb, const char *path, const char *version, const char *referrer, const char **accept, DWORD flags) {
    SetLastError(MARK);
    void *request = HttpOpenRequestA(connection, verb, path, version, referrer, accept, flags, 0);
    mark(name, request);
    return request;
}

__attribute__((unused)) static void closed(const char *name, void *handle) {
    SetLastError(MARK);
    result(name, InternetCloseHandle(handle));
}

static void add_headers(const char *name, void *request, const char *headers, DWORD length, DWORD modifiers) {
    SetLastError(MARK);
    result(name, HttpAddRequestHeadersA(request, headers, length, modifiers));
}

static void add_bytes(const char *bytes, DWORD count) {
    for (DWORD i = 0; i < count; i++) {
        unsigned char ch = (unsigned char)bytes[i];
        if (ch < 32 || ch > 126) {
            add('<');
            add_number(ch);
            add('>');
        } else {
            add((char)ch);
        }
    }
}

static void query(const char *name, void *request, DWORD info, const char *custom, DWORD room, DWORD *index) {
    for (DWORD i = 0; i < sizeof(text); i++) {
        text[i] = (char)0xee;
    }
    if (custom != NULL) {
        DWORD i = 0;
        do {
            text[i] = custom[i];
        } while (custom[i++] != 0);
    }
    DWORD size = room;
    SetLastError(MARK);
    BOOL ok = HttpQueryInfoA(request, info, room == 0 ? NULL : text, &size, index);
    DWORD error = GetLastError();
    add_text(name);
    add('=');
    add_number((DWORD)ok);
    add_text(" n=");
    add_number(size);
    if (index != NULL) {
        add_text(" i=");
        add_number(*index);
    }
    add_error(error);
    if (ok) {
        add_text(" [");
        add_bytes(text, size < 400 ? size : 400);
        add(']');
    }
    finish();
}

static void option(const char *name, void *handle, DWORD id) {
    DWORD value[4] = {0xeeeeeeeeu, 0xeeeeeeeeu, 0xeeeeeeeeu, 0xeeeeeeeeu};
    DWORD size = sizeof(value);
    SetLastError(MARK);
    BOOL ok = InternetQueryOptionA(handle, id, value, &size);
    DWORD error = GetLastError();
    add_text(name);
    add('=');
    add_number((DWORD)ok);
    add_text(" n=");
    add_number(size);
    add_error(error);
    if (ok) {
        add_text(" v=");
        add_number(value[0]);
    }
    finish();
}


typedef unsigned short WCHAR;
IMPORT BOOL WINAPI InternetSetOptionW(void *handle, DWORD option, void *buffer, DWORD length);
IMPORT void *WINAPI InternetOpenW(const WCHAR *agent, DWORD type, const WCHAR *proxy, const WCHAR *bypass, DWORD flags);
IMPORT void *WINAPI InternetConnectW(void *net, const WCHAR *host, DWORD port, const WCHAR *user, const WCHAR *password, DWORD service, DWORD flags, DWORD_PTR context);
IMPORT void *WINAPI HttpOpenRequestW(void *connection, const WCHAR *verb, const WCHAR *path, const WCHAR *version, const WCHAR *referrer, const WCHAR **accept, DWORD flags, DWORD_PTR context);
IMPORT BOOL WINAPI HttpAddRequestHeadersW(void *request, const WCHAR *headers, DWORD length, DWORD modifiers);
IMPORT BOOL WINAPI HttpQueryInfoW(void *request, DWORD info, void *buffer, DWORD *length, DWORD *index);
IMPORT BOOL WINAPI InternetQueryOptionW(void *handle, DWORD option, void *buffer, DWORD *length);

static WCHAR wide[2048];

__attribute__((unused)) static void raw(const char *name, void *request) {
    query(name, request, 0x80000016u, NULL, 2000, NULL);
}

__attribute__((unused)) static void wquery(const char *name, void *request, DWORD info, const WCHAR *custom, DWORD room) {
    for (DWORD i = 0; i < 2048; i++) {
        wide[i] = 0xeeee;
    }
    if (custom != NULL) {
        DWORD i = 0;
        do {
            wide[i] = custom[i];
        } while (custom[i++] != 0);
    }
    DWORD size = room;
    DWORD index = 0;
    SetLastError(MARK);
    BOOL ok = HttpQueryInfoW(request, info, room == 0 ? NULL : wide, &size, &index);
    DWORD error = GetLastError();
    add_text(name);
    add('=');
    add_number((DWORD)ok);
    add_text(" n=");
    add_number(size);
    add_text(" i=");
    add_number(index);
    add_error(error);
    if (ok) {
        add_text(" [");
        for (DWORD i = 0; i < size / 2 && i < 200; i++) {
            if (wide[i] < 32 || wide[i] > 126) {
                add('<');
                add_number(wide[i]);
                add('>');
            } else {
                add((char)wide[i]);
            }
        }
        add_text("] next=");
        add_number(wide[size / 2]);
    }
    finish();
}

static void text_option(const char *name, void *handle, DWORD id, DWORD room, BOOL w) {
    for (DWORD i = 0; i < sizeof(text); i++) {
        text[i] = (char)0xee;
    }
    DWORD size = room;
    SetLastError(MARK);
    BOOL ok = w ? InternetQueryOptionW(handle, id, text, &size) : InternetQueryOptionA(handle, id, text, &size);
    DWORD error = GetLastError();
    add_text(name);
    add('=');
    add_number((DWORD)ok);
    add_text(" n=");
    add_number(size);
    add_error(error);
    if (ok) {
        add_text(" [");
        add_bytes(text, w ? size * 2 + 2 : size + 1);
        add(']');
    }
    finish();
}


void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    void *net = opened("net", "agent", 1, NULL, NULL, 0);
    void *zero = connected("port0", net, "h", 0, NULL, NULL, 3);
    void *big = connected("portbig", net, "h", 70000, NULL, NULL, 3);
    text_option("url-port0", requested("r0", zero, "GET", "/", NULL, NULL, NULL, 0), 34, 500, FALSE);
    text_option("url-port0s", requested("r0s", zero, "GET", "/", NULL, NULL, NULL, 0x00800000u), 34, 500, FALSE);
    text_option("url-portbig", requested("rb", big, "GET", "/", NULL, NULL, NULL, 0), 34, 500, FALSE);
    void *weird = connected("weird-host", net, "a/b:c", 80, NULL, NULL, 3);
    text_option("url-weird", requested("rw", weird, "GET", "/", NULL, NULL, NULL, 0), 34, 500, FALSE);
    void *c = connected("c", net, "h", 80, "", "", 3);
    text_option("user-empty", c, 28, 100, FALSE);
    text_option("password-empty", c, 29, 100, FALSE);
    void *nouser = connected("nouser", net, "h", 80, NULL, "pw", 3);
    text_option("user-null", nouser, 28, 100, FALSE);
    text_option("password-nouser", nouser, 29, 100, FALSE);
    void *r = requested("r", c, "GET", "/", NULL, NULL, NULL, 0);
    text_option("url-w-small", r, 34, 4, TRUE);
    text_option("url-w-fit", r, 34, 18, TRUE);
    text_option("url-w-fit2", r, 34, 36, TRUE);
    text_option("url-a-fit", r, 34, 9, FALSE);
    text_option("url-a-fit2", r, 34, 10, FALSE);
    text_option("agent-w-small", net, 41, 2, TRUE);
    SetLastError(MARK);
    mark("connect-on-connection", InternetConnectA(c, "h", 80, NULL, NULL, 3, 0, 0));
    SetLastError(MARK);
    mark("connect-on-request", InternetConnectA(r, "h", 80, NULL, NULL, 3, 0, 0));
    requested("request-on-request", r, "GET", "/", NULL, NULL, NULL, 0);
    add_headers("add-on-net", net, "X: 1", (DWORD)-1, 0);
    text_option("url-on-connection", c, 34, 100, FALSE);
    option("timeout-connection", c, 6);
    DWORD global = 4321;
    SetLastError(MARK);
    result("set-global", InternetSetOptionA(NULL, 6, &global, 4));
    void *later = opened("later-net", NULL, 1, NULL, NULL, 0);
    option("inherits-global", later, 6);
    option("connect-default", later, 2);
    text_option("null-agent", later, 41, 100, FALSE);
    SetLastError(MARK);
    result("set-wide", InternetSetOptionW(later, 5, &global, 4));
    option("set-wide-value", later, 5);
    DWORD size = 2;
    DWORD small = 0;
    SetLastError(MARK);
    result("short-word", InternetQueryOptionA(later, 6, &small, &size));
    add_text("short-word-size=");
    add_number(size);
    finish();
    size = 100;
    SetLastError(MARK);
    result("null-word", InternetQueryOptionA(later, 6, NULL, &size));
    add_text("null-word-size=");
    add_number(size);
    finish();
    query("no-size-null", r, 0x80000016u, NULL, 0, NULL);
    add_headers("replace-absent-empty", r, "X-Gone:", (DWORD)-1, 0x80000000u);
    add_headers("replace-absent", r, "X-New: 1", (DWORD)-1, 0x80000000u);
    query("after-replace-absent", r, 0x80000016u, NULL, 2000, NULL);
    option("err-option-net", net, 6);
    ExitProcess(42);
}
