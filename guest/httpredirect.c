/*
 * HttpSendRequest のリダイレクト。自分のプロセスのスレッドが 127.0.0.1 で待ち受け、wininet の要求をそのまま書き出して、
 * 道筋ごとに決めた返事を返す。外とは話さない。
 */
#include "httpserver.h"

#define PORT 38765
#define IGNORED 0x80000000u /* INTERNET_FLAG_RELOAD */
#define UNCACHED 0x04000000u /* INTERNET_FLAG_NO_CACHE_WRITE */

static void *HINTERNET_net;

typedef void *(WINAPI *Open)(const char *agent, DWORD type, const char *proxy, const char *bypass, DWORD flags);
typedef void *(WINAPI *Connect)(void *net, const char *host, DWORD port, const char *user, const char *password, DWORD service, DWORD flags, DWORD context);
typedef void *(WINAPI *Request)(void *connection, const char *verb, const char *path, const char *version, const char *referrer, const char **accept, DWORD flags, DWORD context);
typedef BOOL(WINAPI *SendRequest)(void *request, const char *headers, DWORD length, void *body, DWORD size);
typedef BOOL(WINAPI *Query)(void *request, DWORD info, void *buffer, DWORD *length, DWORD *index);
typedef BOOL(WINAPI *Available)(void *request, DWORD *bytes, DWORD flags, DWORD context);
typedef BOOL(WINAPI *Read)(void *request, void *buffer, DWORD length, DWORD *read);
typedef BOOL(WINAPI *Shut)(void *handle);
typedef BOOL(WINAPI *Option)(void *handle, DWORD option, void *buffer, DWORD *length);

static Open internet_open;
static Connect internet_connect;
static Request open_request;
static SendRequest send_request;
static Query query_info;
static Available available;
static Read read_file;
static Shut close_handle;
static Option query_option;

#define TO(code, place) "HTTP/1.1 " code " Moved\r\nLocation: " place "\r\nContent-Length: 0\r\n\r\n"

static const char *answer_of(const char *path) {
    if (has(path, "/r301 ")) return TO("301", "/plain");
    if (has(path, "/r302 ")) return TO("302", "/plain");
    if (has(path, "/r303 ")) return TO("303", "/plain");
    if (has(path, "/r307 ")) return TO("307", "/plain");
    if (has(path, "/r308 ")) return TO("308", "/plain");
    if (has(path, "/r300 ")) return TO("300", "/plain");
    if (has(path, "/dir/rel ")) return TO("302", "next?x=1");
    if (has(path, "/dir/up ")) return TO("302", "../plain");
    if (has(path, "/abs ")) return TO("302", "http://127.0.0.1:38765/plain");
    if (has(path, "/away ")) return TO("302", "http://127.0.0.1:38766/plain");
    if (has(path, "/frag ")) return TO("302", "/plain#part");
    if (has(path, "/space ")) return TO("302", "/pla in");
    if (has(path, "/query ")) return TO("302", "?only=1");
    if (has(path, "/empty ")) return TO("302", "");
    if (has(path, "/nolocation ")) return "HTTP/1.1 302 Moved\r\nContent-Length: 2\r\n\r\nno";
    if (has(path, "/withbody ")) return "HTTP/1.1 302 Moved\r\nLocation: /plain\r\nContent-Length: 5\r\n\r\nmoved";
    if (has(path, "/closing ")) return "HTTP/1.1 302 Moved\r\nLocation: /plain\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
    if (has(path, "/loop ")) return TO("302", "/loop");
    if (has(path, "/two ")) return TO("301", "/r302");
    if (has(path, "/dir/q?")) return TO("302", "next");
    if (has(path, "/badloc ")) return TO("302", "http://");
    if (has(path, "/badport ")) return TO("302", "http://127.0.0.1:99999/");
    if (has(path, "/nine ")) return TO("302", "/nine");
    if (has(path, "/star ")) return TO("302", "*");
    if (has(path, "/slashes ")) return TO("302", "//127.0.0.1:38765/plain");
    if (has(path, "/upper ")) return TO("302", "HTTP://127.0.0.1:38765/plain");
    if (has(path, "/other ")) return TO("302", "http://127.0.0.1:38766/plain");
    if (has(path, "/ftp ")) return TO("302", "ftp://127.0.0.1/plain");
    if (has(path, "/nine ")) return TO("302", "/nine1");
    if (has(path, "/dot ")) return TO("302", "/a/./b/../c d?e f#g");
    return "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Type: text/plain\r\n\r\nok";
}

static int closes(const char *path) {
    return has(path, "/closing ");
}

static void result(const char *name, BOOL ok) {
    DWORD error = GetLastError();
    add_text(name);
    add('=');
    add_number((DWORD)ok);
    add_error(error);
    finish();
}

static void query(void *request, DWORD info, const char *name) {
    static char buffer[1024];
    DWORD size = sizeof(buffer);
    SetLastError(MARK);
    BOOL ok = query_info(request, info, buffer, &size, NULL);
    DWORD error = GetLastError();
    add_text(name);
    add('=');
    add_number((DWORD)ok);
    add_error(error);
    add(' ');
    add_number(size);
    add(' ');
    if (ok) {
        add_bytes(buffer, size);
    }
    finish();
}

static void body(void *request) {
    static char buffer[64];
    for (int round = 0; round < 12; round++) {
        DWORD there = 7777;
        SetLastError(MARK);
        BOOL ok = available(request, &there, 0, 0);
        result("available", ok);
        add_text(" bytes=");
        add_number(there);
        finish();
        DWORD read = 7777;
        SetLastError(MARK);
        ok = read_file(request, buffer, 7, &read);
        DWORD error = GetLastError();
        add_text("read=");
        add_number((DWORD)ok);
        add_error(error);
        add(' ');
        add_number(read);
        add(' ');
        if (ok && read != 7777) {
            add_bytes(buffer, read);
        }
        finish();
        if (!ok || read == 0) {
            return;
        }
    }
}

static void exchange(void *connection, const char *label, const char *verb, const char *path, const char *headers, const char *post, DWORD flags) {
    add_text("== ");
    add_text(label);
    finish();
    received_used = 0;
    SetLastError(MARK);
    void *request = open_request(connection, verb, path, NULL, NULL, NULL, flags, 0);
    result("open", request != NULL);
    SetLastError(MARK);
    DWORD size = post == NULL ? 0 : length(post);
    BOOL ok = send_request(request, headers, headers == NULL ? 0 : (DWORD)-1, (void *)post, size);
    result("send", ok);
    add_text("request=");
    add_bytes(received, received_used);
    finish();
    add_text("connections=");
    add_number(connections);
    finish();
    {
        static char url[512];
        DWORD size = sizeof(url);
        SetLastError(MARK);
        BOOL there = query_option(request, 34, url, &size);
        result("url", there);
        add_text(" ");
        if (there) add_bytes(url, size);
        finish();
    }
    if (!ok) {
        query(request, 19, "status");
        query(request, 22, "raw");
        query(request, 33, "location");
        query(request, 0x80000000u | 22, "sent");
    }
    if (ok) {
        query(request, 19, "status");
        query(request, 22, "raw");
        query(request, 45, "method");
        query(request, 0x80000000u | 22, "sent");
        query(request, 33, "location");
        if ((flags & 0x00200000u) == 0) body(request);
    }
    SetLastError(MARK);
    result("close", close_handle(request));
}

static void load(void) {
    load_sockets();
    HMODULE web = LoadLibraryA("wininet.dll");
    internet_open = (Open)proc(web, "InternetOpenA");
    internet_connect = (Connect)proc(web, "InternetConnectA");
    open_request = (Request)proc(web, "HttpOpenRequestA");
    send_request = (SendRequest)proc(web, "HttpSendRequestA");
    query_info = (Query)proc(web, "HttpQueryInfoA");
    available = (Available)proc(web, "InternetQueryDataAvailable");
    read_file = (Read)proc(web, "InternetReadFile");
    close_handle = (Shut)proc(web, "InternetCloseHandle");
    query_option = (Option)proc(web, "InternetQueryOptionA");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    load();
    SOCKET listening = serve_on(PORT);

    HINTERNET_net = internet_open("sake test", 1, NULL, NULL, 0);
    void *connection = internet_connect(HINTERNET_net, "127.0.0.1", PORT, NULL, NULL, 3, 0, 0);
    DWORD fresh = IGNORED | UNCACHED;
    exchange(connection, "get r300", "GET", "/r300", "X-Extra: 1\r\n", NULL, fresh);
    exchange(connection, "post r300", "POST", "/r300", "Content-Type: text/plain\r\n", "a=1", fresh);
    exchange(connection, "get r301", "GET", "/r301", "X-Extra: 1\r\n", NULL, fresh);
    exchange(connection, "post r301", "POST", "/r301", "Content-Type: text/plain\r\n", "a=1", fresh);
    exchange(connection, "get r302", "GET", "/r302", "X-Extra: 1\r\n", NULL, fresh);
    exchange(connection, "post r302", "POST", "/r302", "Content-Type: text/plain\r\n", "a=1", fresh);
    exchange(connection, "get r303", "GET", "/r303", "X-Extra: 1\r\n", NULL, fresh);
    exchange(connection, "post r303", "POST", "/r303", "Content-Type: text/plain\r\n", "a=1", fresh);
    exchange(connection, "get r307", "GET", "/r307", "X-Extra: 1\r\n", NULL, fresh);
    exchange(connection, "post r307", "POST", "/r307", "Content-Type: text/plain\r\n", "a=1", fresh);
    exchange(connection, "get r308", "GET", "/r308", "X-Extra: 1\r\n", NULL, fresh);
    exchange(connection, "post r308", "POST", "/r308", "Content-Type: text/plain\r\n", "a=1", fresh);
    exchange(connection, "post headers", "POST", "/r302", "X-Extra: 1\r\nContent-Type: a/b\r\nAccept: text/*\r\nContent-Encoding: identity\r\n", "a=1", fresh);
    exchange(connection, "put r302", "PUT", "/r302", NULL, "data", fresh);
    exchange(connection, "put r307", "PUT", "/r307", NULL, "data", fresh);
    exchange(connection, "put r303", "PUT", "/r303", "Content-Type: a/b\r\n", "a=1", fresh);
    exchange(connection, "delete r301", "DELETE", "/r301", NULL, NULL, fresh);
    exchange(connection, "options r303", "OPTIONS", "/r303", NULL, NULL, fresh);
    exchange(connection, "head r302", "HEAD", "/r302", NULL, NULL, fresh);
    exchange(connection, "head r303", "HEAD", "/r303", NULL, NULL, fresh);
    exchange(connection, "head r307", "HEAD", "/r307", NULL, NULL, fresh);
    exchange(connection, "dir/rel", "GET", "/dir/rel", NULL, NULL, fresh);
    exchange(connection, "dir/up", "GET", "/dir/up", NULL, NULL, fresh);
    exchange(connection, "dir/q?z=1", "GET", "/dir/q?z=1", NULL, NULL, fresh);
    exchange(connection, "abs", "GET", "/abs", NULL, NULL, fresh);
    exchange(connection, "slashes", "GET", "/slashes", NULL, NULL, fresh);
    exchange(connection, "upper", "GET", "/upper", NULL, NULL, fresh);
    exchange(connection, "away", "GET", "/away", NULL, NULL, fresh);
    exchange(connection, "frag", "GET", "/frag", NULL, NULL, fresh);
    exchange(connection, "space", "GET", "/space", NULL, NULL, fresh);
    exchange(connection, "query", "GET", "/query", NULL, NULL, fresh);
    exchange(connection, "empty", "GET", "/empty", NULL, NULL, fresh);
    exchange(connection, "dot", "GET", "/dot", NULL, NULL, fresh);
    exchange(connection, "star", "GET", "/star", NULL, NULL, fresh);
    exchange(connection, "ftp", "GET", "/ftp", NULL, NULL, fresh);
    exchange(connection, "badloc", "GET", "/badloc", NULL, NULL, fresh);
    exchange(connection, "badport", "GET", "/badport", NULL, NULL, fresh);
    exchange(connection, "nolocation", "GET", "/nolocation", NULL, NULL, fresh);
    exchange(connection, "withbody", "GET", "/withbody", NULL, NULL, fresh);
    exchange(connection, "closing", "GET", "/closing", NULL, NULL, fresh);
    exchange(connection, "two", "GET", "/two", NULL, NULL, fresh);
    exchange(connection, "loop", "GET", "/loop", NULL, NULL, fresh);
    exchange(connection, "other", "GET", "/other", NULL, NULL, fresh);
    exchange(connection, "off", "GET", "/r302", NULL, NULL, fresh | 0x00200000u);
    exchange(connection, "off post", "POST", "/r307", NULL, "a=1", fresh | 0x00200000u);
    close_handle(HINTERNET_net);
    close_socket(listening);
    ExitProcess(42);
}
