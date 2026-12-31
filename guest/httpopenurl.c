/*
 * InternetOpenUrl: URL の分け方、送る要求、返るハンドル、断る URL とハンドル。
 */
#include "httpserver.h"

#define PORT 38865
#define FRESH 0x84000000u /* INTERNET_FLAG_RELOAD | INTERNET_FLAG_NO_CACHE_WRITE */
#define BASE "http://127.0.0.1:38865"

typedef unsigned short wchar;
typedef void *(WINAPI *Open)(const char *agent, DWORD type, const char *proxy, const char *bypass, DWORD flags);
typedef void *(WINAPI *Connect)(void *net, const char *host, DWORD port, const char *user, const char *password, DWORD service, DWORD flags, DWORD context);
typedef void *(WINAPI *OpenUrl)(void *net, const char *url, const char *headers, DWORD length, DWORD flags, DWORD context);
typedef void *(WINAPI *OpenUrlWide)(void *net, const wchar *url, const wchar *headers, DWORD length, DWORD flags, DWORD context);
typedef BOOL(WINAPI *SendRequest)(void *request, const char *headers, DWORD length, void *body, DWORD size);
typedef BOOL(WINAPI *Query)(void *request, DWORD info, void *buffer, DWORD *length, DWORD *index);
typedef BOOL(WINAPI *Read)(void *request, void *buffer, DWORD length, DWORD *read);
typedef BOOL(WINAPI *Shut)(void *handle);
typedef BOOL(WINAPI *Option)(void *handle, DWORD option, void *buffer, DWORD *length);

static Open internet_open;
static Connect internet_connect;
static OpenUrl open_url;
static OpenUrlWide open_url_wide;
static SendRequest send_request;
static Query query_info;
static Read read_file;
static Shut close_handle;
static Option query_option;
static void *net;

static const char *answer_of(const char *path) {
    if (has(path, "/404 ")) return "HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\n\r\nno";
    if (has(path, "/redir ")) return "HTTP/1.1 302 Moved\r\nLocation: /to\r\nContent-Length: 0\r\n\r\n";
    return "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
}

static int closes(const char *path) {
    (void)path;
    return 0;
}

static void result(const char *name, BOOL ok) {
    DWORD error = GetLastError();
    add_text(name);
    add('=');
    add_number((DWORD)ok);
    add_error(error);
    finish();
}

static void option(void *handle, DWORD id, const char *name) {
    static char buffer[512];
    DWORD size = sizeof(buffer);
    SetLastError(MARK);
    BOOL ok = query_option(handle, id, buffer, &size);
    result(name, ok);
    if (ok) {
        add_text(" ");
        add_bytes(buffer, size);
        finish();
    }
}

static void sent(void) {
    add_text("request=");
    add_bytes(received, received_used);
    finish();
    add_text("connections=");
    add_number(connections);
    finish();
}

/* 開いた要求のハンドルを調べて閉じる。 */
static void inspect(void *request) {
    static char buffer[64];
    static DWORD word[2];
    DWORD size = sizeof(word);
    sent();
    option(request, 9, "type");
    option(request, 34, "url");
    option(request, 45, "context");
    option(request, 28, "user");
    size = sizeof(word);
    SetLastError(MARK);
    BOOL ok = query_option(request, 21, word, &size);
    result("parent", ok);
    void *parent = ok ? (void *)(SIZE_T)word[0] : NULL;
    size = sizeof(word);
    SetLastError(MARK);
    result("parentkind", query_option(parent, 9, word, &size));
    add_number(word[0]);
    finish();
    size = sizeof(buffer);
    SetLastError(MARK);
    result("status", query_info(request, 19, buffer, &size, NULL));
    add_bytes(buffer, size);
    finish();
    DWORD got = 0;
    SetLastError(MARK);
    result("read", read_file(request, buffer, 8, &got));
    add_bytes(buffer, got);
    finish();
    received_used = 0;
    SetLastError(MARK);
    result("resend", send_request(request, NULL, 0, NULL, 0));
    sent();
    SetLastError(MARK);
    result("close", close_handle(request));
    SetLastError(MARK);
    result("parentclose", close_handle(parent));
}

static void one(const char *label, void *from, const char *url, const char *headers, DWORD length, DWORD flags) {
    add_text("== ");
    add_text(label);
    finish();
    received_used = 0;
    SetLastError(MARK);
    void *request = open_url(from, url, headers, length, flags, 77);
    result("open", request != NULL);
    if (request != NULL) {
        inspect(request);
    }
}

static void get(const char *label, const char *url) {
    one(label, net, url, NULL, 0, FRESH);
}

static void load(void) {
    load_sockets();
    HMODULE web = LoadLibraryA("wininet.dll");
    internet_open = (Open)proc(web, "InternetOpenA");
    internet_connect = (Connect)proc(web, "InternetConnectA");
    open_url = (OpenUrl)proc(web, "InternetOpenUrlA");
    open_url_wide = (OpenUrlWide)proc(web, "InternetOpenUrlW");
    send_request = (SendRequest)proc(web, "HttpSendRequestA");
    query_info = (Query)proc(web, "HttpQueryInfoA");
    read_file = (Read)proc(web, "InternetReadFile");
    close_handle = (Shut)proc(web, "InternetCloseHandle");
    query_option = (Option)proc(web, "InternetQueryOptionA");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    load();
    SOCKET listening = serve_on(PORT);
    net = internet_open("sake test", 1, NULL, NULL, 0);
    get("plain", BASE "/a");
    one("keep", net, BASE "/k", NULL, 0, FRESH | 0x00400000u);
    one("headers", net, BASE "/h", "X-A: 1\r\nX-B: 2", (DWORD)-1, FRESH);
    one("headers length", net, BASE "/h", "X-A: 1\r\nX-B: 2", 6, FRESH);
    one("headers null", net, BASE "/h", NULL, (DWORD)-1, FRESH);
    one("headers host", net, BASE "/h", "Host: other\r\nUser-Agent: z\r\n", (DWORD)-1, FRESH);
    get("user", "http://bob:pw@127.0.0.1:38865/u");
    get("query", BASE "/q?x=1 2#frag");
    get("no path", BASE);
    get("query only", BASE "?z=1");
    get("upper", "HTTP://127.0.0.1:38865/U");
    get("dots", BASE "/x/../y/./z");
    get("trailing space", BASE "/s  ");
    get("high bytes", BASE "/h\xe9?q=\xe9");
    get("not found", BASE "/404");
    get("redirect", BASE "/redir");
    one("no redirect", net, BASE "/redir", NULL, 0, FRESH | 0x00200000u);
    get("backslash", "http:\\\\127.0.0.1:38865\\b");
    get("leading space", "  " BASE "/s");
    get("no scheme", "127.0.0.1:38865/n");
    get("bare", "localhost");
    get("empty", "");
    get("null", NULL);
    get("no host", "http:///x");
    get("scheme only", "http:");
    get("one slash", "http:/127.0.0.1:38865/o");
    get("big port", "http://127.0.0.1:99999/");
    get("gopher", "gopher://127.0.0.1:38865/g");
    get("unknown", "foo://127.0.0.1/");
    get("mailto", "mailto:a@b");
    get("https plain", "https://127.0.0.1:38865/t");
    one("secure flag", net, BASE "/sf", NULL, 0, FRESH | 0x00800000u);
    get("closed", "http://127.0.0.1:38999/c");
    one("null handle", NULL, BASE "/nn", NULL, 0, FRESH);
    void *connection = internet_connect(net, "127.0.0.1", PORT, NULL, NULL, 3, 0, 0);
    one("connect handle", connection, BASE "/oc", NULL, 0, FRESH);
    add_text("== wide");
    finish();
    static const wchar wide[] = L"http://127.0.0.1:38865/w\x00e9 x";
    received_used = 0;
    SetLastError(MARK);
    void *request = open_url_wide(net, wide, L"X-W: \x00e9", (DWORD)-1, FRESH, 77);
    result("open", request != NULL);
    if (request != NULL) {
        inspect(request);
    }
    close_handle(net);
    close_socket(listening);
    ExitProcess(42);
}
