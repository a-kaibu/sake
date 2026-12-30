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


typedef unsigned short WCHAR;
IMPORT void *WINAPI InternetOpenW(const WCHAR *agent, DWORD type, const WCHAR *proxy, const WCHAR *bypass, DWORD flags);
IMPORT void *WINAPI InternetConnectW(void *net, const WCHAR *host, DWORD port, const WCHAR *user, const WCHAR *password, DWORD service, DWORD flags, DWORD_PTR context);
IMPORT void *WINAPI HttpOpenRequestW(void *connection, const WCHAR *verb, const WCHAR *path, const WCHAR *version, const WCHAR *referrer, const WCHAR **accept, DWORD flags, DWORD_PTR context);
IMPORT BOOL WINAPI HttpAddRequestHeadersW(void *request, const WCHAR *headers, DWORD length, DWORD modifiers);
IMPORT BOOL WINAPI HttpQueryInfoW(void *request, DWORD info, void *buffer, DWORD *length, DWORD *index);
IMPORT BOOL WINAPI InternetQueryOptionW(void *handle, DWORD option, void *buffer, DWORD *length);

static WCHAR wide[2048];

static void raw(const char *name, void *request) {
    query(name, request, 0x80000016u, NULL, 2000, NULL);
}

static void wquery(const char *name, void *request, DWORD info, const WCHAR *custom, DWORD room) {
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
    void *connection = connected("connection", net, "Example.Invalid", 8080, "user", "pw", 3);
    void *plain = connected("connection80", net, "example.invalid", 80, NULL, NULL, 3);
    void *secure = connected("connection443", net, "example.invalid", 443, NULL, NULL, 3);
    raw("verb-spaces", requested("v1", plain, "  put  ", "/", NULL, NULL, NULL, 0));
    raw("verb-inner", requested("v2", plain, "a b", "/", NULL, NULL, NULL, 0));
    raw("path-spaces", requested("v3", plain, "GET", "  /x  ", NULL, "  http://r/  ", NULL, 0));
    void *r1 = requested("r1", connection, "GET", "p/q?x#y", NULL, NULL, NULL, 0);
    void *r2 = requested("r2", plain, "GET", "/a b", NULL, NULL, NULL, 0x00800000u);
    void *r3 = requested("r3", secure, "GET", "/", NULL, NULL, NULL, 0x00800000u);
    void *r4 = requested("r4", secure, "GET", "/", NULL, NULL, NULL, 0);
    text_option("url-r1", r1, 34, 500, FALSE);
    text_option("url-r2", r2, 34, 500, FALSE);
    text_option("url-r3", r3, 34, 500, FALSE);
    text_option("url-r4", r4, 34, 500, FALSE);
    text_option("url-connection", connection, 34, 500, FALSE);
    text_option("url-net", net, 34, 500, FALSE);
    text_option("url-w", r1, 34, 500, TRUE);
    text_option("url-small", r1, 34, 10, FALSE);
    text_option("agent-net", net, 41, 500, FALSE);
    text_option("agent-request", r1, 41, 500, FALSE);
    text_option("user-connection", connection, 28, 500, FALSE);
    text_option("password-connection", connection, 29, 500, FALSE);
    text_option("user-request", r1, 28, 500, FALSE);
    option("flags-secure", r3, 31);
    option("flags-option", r4, 31);
    option("handle-type-connection", connection, 9);
    add_headers("tab", r1, "H-T:\tv\t\r\nH-U :\t u u \t", (DWORD)-1, 0);
    add_headers("name-tab", r1, "\tH-V: 1", (DWORD)-1, 0);
    raw("tabs", r1);
    static const WCHAR *waccept[] = {L"text/html", NULL};
    void *w = HttpOpenRequestW(plain, L"POST", L"/w\x3042", NULL, L"http://ref/", waccept, 0, 0);
    mark("wrequest", w);
    SetLastError(MARK);
    result("wadd", HttpAddRequestHeadersW(w, L"H-W: \x3042\x3044\r\nH-X: 2", (DWORD)-1, 0));
    wquery("wraw", w, 0x80000016u, NULL, 2000);
    wquery("wraw-short", w, 0x80000016u, NULL, 20);
    wquery("wraw-zero", w, 0x80000016u, NULL, 0);
    wquery("wcustom", w, 0x8000ffffu, L"h-w", 100);
    wquery("wcustom-small", w, 0x8000ffffu, L"h-w", 4);
    wquery("wcustom-exact", w, 0x8000ffffu, L"h-x", 2);
    wquery("wcustom-fit", w, 0x8000ffffu, L"h-x", 4);
    wquery("wnumber", w, 0xa000ffffu, L"h-x", 4);
    query("a-of-wide", w, 0x80000016u, NULL, 2000, NULL);
    DWORD ix = 0;
    query("a-exact", w, 0x8000ffffu, "h-x", 1, &ix);
    ix = 0;
    query("a-below", w, 0x8000ffffu, "h-x", 0, &ix);
    ix = 0;
    query("a-above", w, 0x8000ffffu, "H-W", 6, &ix);
    ix = 0;
    query("a-long", w, 0x8000ffffu, "H-W", 5, &ix);
    ix = 0;
    query("a-exact-raw", w, 0x80000016u, NULL, 0x55, &ix);
    ix = 0;
    query("a-exact-number", w, 0xa000ffffu, "h-x", 3, &ix);
    SetLastError(MARK);
    result("close-junk", InternetCloseHandle((void *)0x1234));
    closed("close-net", net);
    ExitProcess(42);
}
