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

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (DWORD type = 0; type < 6; type++) {
        add_text("type");
        add_number(type);
        add(' ');
        void *net = opened("open", "agent", type, NULL, NULL, 0);
        if (net != NULL) {
            closed("close", net);
        }
    }
    opened("open-proxy", "agent", 3, "proxy:8080", NULL, 0);
    opened("open-noagent", NULL, 1, NULL, NULL, 0);
    opened("open-emptyagent", "", 1, NULL, NULL, 0);
    opened("open-async", "a", 1, NULL, NULL, 0x10000000u);
    opened("open-offline", "a", 1, NULL, NULL, 0x01000000u);
    opened("open-flag1", "a", 1, NULL, NULL, 1);

    void *net = opened("net", "agent/1.0", 1, NULL, NULL, 0);
    connected("connect-nullnet", NULL, "host", 80, NULL, NULL, 3);
    connected("connect-nullhost", net, NULL, 80, NULL, NULL, 3);
    connected("connect-emptyhost", net, "", 80, NULL, NULL, 3);
    connected("connect-ftp-service", net, "host", 80, NULL, NULL, 1);
    connected("connect-gopher-service", net, "host", 80, NULL, NULL, 2);
    connected("connect-service0", net, "host", 80, NULL, NULL, 0);
    connected("connect-service4", net, "host", 80, NULL, NULL, 4);
    connected("connect-badhost", net, "a/b:c", 80, NULL, NULL, 3);
    connected("connect-port0", net, "host", 0, NULL, NULL, 3);
    connected("connect-port-big", net, "host", 70000, NULL, NULL, 3);
    connected("connect-userpass", net, "host", 80, "u", "p", 3);
    void *connection = connected("connection", net, "example.invalid", 8080, NULL, NULL, 3);

    requested("request-nullnet", NULL, "GET", "/", NULL, NULL, NULL, 0);
    requested("request-onsession", net, "GET", "/", NULL, NULL, NULL, 0);
    static const char *accept[] = {"text/html", "image/*", NULL};
    static const char *empty[] = {NULL};
    void *request = requested("request", connection, "POST", "/p/a?q=1", NULL, "http://ref/", accept, 0x80000000u);
    void *plain = requested("request-defaults", connection, NULL, NULL, NULL, NULL, NULL, 0);
    requested("request-noslash", connection, "GET", "p", NULL, NULL, NULL, 0);
    requested("request-crlf", connection, "GET", "/a\r\nb", NULL, NULL, NULL, 0);
    requested("request-space", connection, "GET", "/a b", NULL, NULL, NULL, 0);
    requested("request-emptyverb", connection, "", "/", NULL, NULL, NULL, 0);
    requested("request-emptyaccept", connection, "GET", "/", NULL, NULL, empty, 0);
    void *old = requested("request-version", connection, "GET", "/", "HTTP/1.0", NULL, NULL, 0);

    query("raw-new", request, 0x80000016u, NULL, 2000, NULL);
    query("raw-plain", plain, 0x80000016u, NULL, 2000, NULL);
    query("raw-version", old, 0x80000016u, NULL, 2000, NULL);
    query("raw21", request, 0x80000015u, NULL, 2000, NULL);
    query("raw-short", request, 0x80000016u, NULL, 10, NULL);
    query("raw-zero", request, 0x80000016u, NULL, 0, NULL);
    query("method", request, 0x8000002du, NULL, 100, NULL);
    query("version", request, 0x80000012u, NULL, 100, NULL);
    query("status", request, 0x13u, NULL, 100, NULL);
    query("status-num", request, 0x20000013u, NULL, 100, NULL);
    query("statustext", request, 0x14u, NULL, 100, NULL);
    query("response-header", request, 0x1u, NULL, 100, NULL);
    query("response-raw", request, 0x16u, NULL, 100, NULL);
    query("onsession", net, 0x80000016u, NULL, 2000, NULL);
    query("onconnection", connection, 0x80000016u, NULL, 2000, NULL);

    add_headers("add-nothing", request, "", 0, 0x20000000u);
    add_headers("add-basic", request, "X-One: 1\r\nX-Two:2\r\n", (DWORD)-1, 0x20000000u);
    add_headers("add-again", request, "X-One: 3", (DWORD)-1, 0x20000000u);
    add_headers("add-zero-modifier", request, "X-Zero: 1", (DWORD)-1, 0);
    add_headers("add-zero-modifier-again", request, "X-Zero: 2", (DWORD)-1, 0);
    add_headers("add-if-new-existing", request, "X-One: 4", (DWORD)-1, 0x10000000u);
    add_headers("add-if-new", request, "X-New: 4", (DWORD)-1, 0x10000000u);
    add_headers("comma", request, "X-Two: 5", (DWORD)-1, 0x40000000u);
    add_headers("semicolon", request, "X-Two: 6", (DWORD)-1, 0x01000000u);
    add_headers("replace", request, "X-New: 7", (DWORD)-1, 0x80000000u);
    add_headers("replace-missing", request, "X-Missing: 7", (DWORD)-1, 0x80000000u);
    add_headers("replace-add", request, "X-Missing: 8", (DWORD)-1, 0x80000000u | 0x20000000u);
    add_headers("replace-empty", request, "X-One:", (DWORD)-1, 0x80000000u);
    add_headers("no-colon", request, "noColon", (DWORD)-1, 0x20000000u);
    add_headers("space-name", request, "a b: 1", (DWORD)-1, 0x20000000u);
    add_headers("empty-name", request, ": 1", (DWORD)-1, 0x20000000u);
    add_headers("empty-value", request, "X-Empty:", (DWORD)-1, 0x20000000u);
    add_headers("lf-only", request, "X-Lf: 1\nX-Lf2: 2", (DWORD)-1, 0x20000000u);
    add_headers("trim", request, "X-Trim:   v   \r\n\r\nX-After: 1", (DWORD)-1, 0x20000000u);
    add_headers("partial-length", request, "X-Part: 12345", 9, 0x20000000u);
    add_headers("null", request, NULL, 0, 0x20000000u);
    add_headers("onconnection", connection, "X-C: 1", (DWORD)-1, 0x20000000u);
    query("raw-added", request, 0x80000016u, NULL, 2000, NULL);

    DWORD index = 0;
    query("one-0", request, 0x8000ffffu, "X-Two", 100, &index);
    query("one-1", request, 0x8000ffffu, "X-Two", 100, &index);
    index = 0;
    query("zero-0", request, 0x8000ffffu, "x-zero", 100, &index);
    query("zero-1", request, 0x8000ffffu, "x-zero", 100, &index);
    query("zero-2", request, 0x8000ffffu, "x-zero", 100, &index);
    query("absent", request, 0x8000ffffu, "X-None", 100, NULL);
    query("small", request, 0x8000ffffu, "X-Two", 2, NULL);
    query("named-agent", request, 0x80000000u | 39u, NULL, 100, NULL);
    query("named-accept", request, 0x80000000u | 24u, NULL, 100, NULL);
    query("named-referer", request, 0x80000000u | 35u, NULL, 100, NULL);
    query("named-host", request, 0x80000000u | 55u, NULL, 100, NULL);
    query("number", request, 0xa000ffffu, "X-One", 100, NULL);
    query("unknown-kind", request, 0x800000c8u, NULL, 100, NULL);

    option("type-net", net, 9);
    option("type-connection", connection, 9);
    option("type-request", request, 9);
    option("connect-timeout", request, 2);
    option("send-timeout", request, 5);
    option("receive-timeout", request, 6);
    option("flags", request, 31);
    DWORD value = 1500;
    SetLastError(MARK);
    result("set-receive", InternetSetOptionA(net, 6, &value, 4));
    option("receive-net", net, 6);
    option("receive-request", request, 6);
    value = 2500;
    SetLastError(MARK);
    result("set-receive-request", InternetSetOptionA(request, 6, &value, 4));
    option("receive-request2", request, 6);
    SetLastError(MARK);
    result("set-short", InternetSetOptionA(net, 6, &value, 2));
    SetLastError(MARK);
    result("set-null", InternetSetOptionA(net, 6, NULL, 4));
    SetLastError(MARK);
    result("set-onnull", InternetSetOptionA(NULL, 6, &value, 4));
    option("query-onnull", NULL, 6);

    closed("close-request", request);
    closed("close-request-again", request);
    closed("close-null", NULL);
    closed("close-connection", connection);
    closed("close-child-of-closed", plain);
    closed("close-net", net);
    query("after-close", old, 0x80000016u, NULL, 2000, NULL);
    ExitProcess(42);
}
