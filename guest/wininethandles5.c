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

__attribute__((unused)) static void *opened(const char *name, const char *agent, DWORD type, const char *proxy, const char *bypass, DWORD flags) {
    SetLastError(MARK);
    void *net = InternetOpenA(agent, type, proxy, bypass, flags);
    mark(name, net);
    return net;
}

__attribute__((unused)) static void *connected(const char *name, void *net, const char *host, DWORD port, const char *user, const char *password, DWORD service) {
    SetLastError(MARK);
    void *connection = InternetConnectA(net, host, port, user, password, service, 0, 0);
    mark(name, connection);
    return connection;
}

__attribute__((unused)) static void *requested(const char *name, void *connection, const char *verb, const char *path, const char *version, const char *referrer, const char **accept, DWORD flags) {
    SetLastError(MARK);
    void *request = HttpOpenRequestA(connection, verb, path, version, referrer, accept, flags, 0);
    mark(name, request);
    return request;
}

__attribute__((unused)) static void closed(const char *name, void *handle) {
    SetLastError(MARK);
    result(name, InternetCloseHandle(handle));
}

__attribute__((unused)) static void add_headers(const char *name, void *request, const char *headers, DWORD length, DWORD modifiers) {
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

__attribute__((unused)) static void query(const char *name, void *request, DWORD info, const char *custom, DWORD room, DWORD *index) {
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

__attribute__((unused)) static void option(const char *name, void *handle, DWORD id) {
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
    void *h = connected("c", net, "h", 80, NULL, NULL, 3);
    for (DWORD byte = 1; byte < 256; byte++) {
        char path[4] = {'/', (char)byte, 'z', 0};
        add_text("path ");
        add_number(byte);
        add(' ');
        void *r = HttpOpenRequestA(h, "GET", path, NULL, NULL, NULL, 0, 0);
        text_option("url", r, 34, 100, FALSE);
        InternetCloseHandle(r);
        char host[4] = {'a', (char)byte, 'b', 0};
        void *c = InternetConnectA(net, host, 80, NULL, NULL, 3, 0, 0);
        add_text("host ");
        add_number(byte);
        add(' ');
        if (c == NULL) {
            add_number(GetLastError());
            finish();
            continue;
        }
        r = HttpOpenRequestA(c, "GET", "/", NULL, NULL, NULL, 0, 0);
        text_option("url", r, 34, 100, FALSE);
        InternetCloseHandle(c);
    }
    static const char *paths[] = {"/a?b c#d e", "/a#b c?d e", "/%41 %zz%", "/a\\b", "//a//b", "/a/./b/../c", "", "p", "?q", "#f", NULL};
    for (DWORD i = 0; paths[i] != NULL; i++) {
        add_number(i);
        add(' ');
        void *r = HttpOpenRequestA(h, "GET", paths[i], NULL, NULL, NULL, 0, 0);
        text_option("url", r, 34, 100, FALSE);
        InternetCloseHandle(r);
    }
    ExitProcess(42);
}
