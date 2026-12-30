/* HttpOpenRequest の要求の行と HttpAddRequestHeaders の細かな決まり。通信はしない。ハンドルの値は書かない。 */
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

static void closed(const char *name, void *handle) {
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


static void raw(const char *name, void *request) {
    query(name, request, 0x80000016u, NULL, 2000, NULL);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    void *net = opened("net", "agent", 1, NULL, NULL, 0);
    void *connection = connected("connection", net, "example.invalid", 80, NULL, NULL, 3);
    raw("path-crlf", requested("r1", connection, "GET", "/a\r\nb", NULL, NULL, NULL, 0));
    raw("path-space", requested("r2", connection, "GET", "/a b?c d#e", NULL, NULL, NULL, 0));
    raw("path-noslash", requested("r3", connection, "GET", "p/q", NULL, NULL, NULL, 0));
    raw("path-empty", requested("r4", connection, "GET", "", NULL, NULL, NULL, 0));
    raw("path-high", requested("r5", connection, "GET", "/\xe9\x82\xa0%20<>", NULL, NULL, NULL, 0));
    raw("path-dots", requested("r6", connection, "GET", "/a/./b/../c", NULL, NULL, NULL, 0));
    raw("path-url", requested("r7", connection, "GET", "http://other/x", NULL, NULL, NULL, 0));
    raw("path-two-slash", requested("r8", connection, "GET", "//x/y", NULL, NULL, NULL, 0));
    raw("path-noencode", requested("r9", connection, "GET", "/a b\x01", NULL, NULL, NULL, 0x04000000u));
    raw("verb-empty", requested("r10", connection, "", "/", NULL, NULL, NULL, 0));
    raw("verb-lower", requested("r11", connection, "get ", "/", NULL, NULL, NULL, 0));
    raw("referrer-empty", requested("r12", connection, "GET", "/", NULL, "", NULL, 0));
    static const char *one[] = {"", "text/plain", NULL};
    raw("accept-empty-first", requested("r13", connection, "GET", "/", NULL, NULL, one, 0));
    void *r = requested("r", connection, "GET", "/", NULL, "http://ref/", NULL, 0);
    add_headers("a1", r, "H-A: 1\r\nH-B: 2\r\nH-A: 3\r\nH-C: 4", (DWORD)-1, 0);
    raw("four", r);
    add_headers("replace-a", r, "H-A: 9", (DWORD)-1, 0x80000000u);
    raw("after-replace", r);
    add_headers("comma-a", r, "H-A: 5", (DWORD)-1, 0x40000000u);
    raw("after-comma", r);
    add_headers("replace-b-add", r, "h-b: 7", (DWORD)-1, 0x80000000u | 0x20000000u);
    raw("after-replace-add", r);
    add_headers("replace-if-new", r, "H-C: 8", (DWORD)-1, 0x80000000u | 0x10000000u);
    raw("after-replace-if-new", r);
    add_headers("comma-missing", r, "H-D: 1", (DWORD)-1, 0x40000000u);
    add_headers("semi-comma", r, "H-D: 2", (DWORD)-1, 0x40000000u | 0x01000000u);
    add_headers("if-new-add", r, "H-D: 3", (DWORD)-1, 0x10000000u | 0x20000000u);
    add_headers("only-coalesce-semi", r, "H-E: 1", (DWORD)-1, 0x01000000u);
    add_headers("many", r, "Z-1: 1\r\nbad\r\nZ-2: 2", (DWORD)-1, 0);
    add_headers("leading-blank", r, "\r\n\r\nZ-3: 3", (DWORD)-1, 0);
    add_headers("cr-only", r, "Z-4: 4\rZ-5: 5", (DWORD)-1, 0);
    add_headers("name-space", r, " Z-6 : 6 ", (DWORD)-1, 0);
    add_headers("colon-value", r, "Z-7:: 7:8", (DWORD)-1, 0);
    add_headers("ref-replace", r, "Referer: http://two/", (DWORD)-1, 0x80000000u);
    add_headers("ref-add", r, "Referer: http://three/", (DWORD)-1, 0);
    add_headers("unknown-flag", r, "Z-8: 1", (DWORD)-1, 0x00000001u);
    add_headers("nul-inside", r, "Z-9: 1\0Z-10: 2", 14, 0);
    raw("end", r);
    DWORD index = 0;
    query("ha", r, 0x8000ffffu, "H-A", 100, &index);
    query("ha2", r, 0x8000ffffu, "H-A", 100, &index);
    index = 5;
    query("ha-far", r, 0x8000ffffu, "H-A", 100, &index);
    query("status-code-custom", r, 0x8000ffffu, ":status", 100, NULL);
    query("content-type", r, 0x80000001u, NULL, 100, NULL);
    query("custom-nobuffer", r, 0x8000ffffu, NULL, 0, NULL);
    query("query-flag-num-str", r, 0xa000ffffu, "H-B", 100, NULL);
    query("num-short", r, 0xa000ffffu, "H-B", 2, NULL);
    option("url", r, 34);
    option("secure-flags", r, 31);
    option("context", r, 45);
    closed("close-net", net);
    ExitProcess(42);
}
