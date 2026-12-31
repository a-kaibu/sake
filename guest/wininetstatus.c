/*
 * wininet の状態の知らせ (InternetSetStatusCallback): 呼ぶ順と中身、呼び出し側の値、手続きの引き継ぎ、W の手続き、閉じる順。
 */
#define CONCURRENT
#include "wininettold.h"

#define PORT 38888

static Open internet_open_wide;
static Connect internet_connect_wide;
static Set set_status_wide;

static const char *answer_of(const char *path) {
    if (has(path, "/redir")) return "HTTP/1.1 302 Found\r\nLocation: /after\r\nContent-Length: 4\r\n\r\ngone";
    if (has(path, "/abs")) return "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:38888/after2\r\nContent-Length: 0\r\n\r\n";
    if (has(path, "/after")) return "HTTP/1.1 200 OK\r\nCache-Control: max-age=3600\r\nContent-Length: 5\r\n\r\nafter";
    if (has(path, "/drop")) return "HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nonce";
    if (has(path, "/close")) return "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 3\r\n\r\nbye";
    if (has(path, "/deny")) return "HTTP/1.1 401 Denied\r\nWWW-Authenticate: Basic realm=\"r\"\r\nContent-Length: 2\r\n\r\nno";
    if (has(path, "/head")) return "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\n";
    if (has(path, "/cookie/set")) return "HTTP/1.1 200 OK\r\nSet-Cookie: a=1\r\nSet-Cookie: b=2; expires=Fri, 01 Jan 9999 00:00:00 GMT\r\nContent-Length: 2\r\n\r\nok";
    return "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello";
}

static int closes(const char *path) {
    return has(path, "/drop") || has(path, "/close");
}

static void callbacks(void) {
    label("set");
    SetLastError(MARK);
    Status before = set_status(net, told);
    result("before", (DWORD)before);
    add_text("same=");
    add_number(set_status(net, told) == told);
    finish();
    SetLastError(MARK);
    Status bad = set_status((void *)0x1234, told);
    add_text("bad=");
    add_number((DWORD)(SIZE_T)bad);
    add_error(GetLastError());
    finish();
}

static void sends(void) {
    exchange("first", host, "GET", "/ok", RELOAD | NO_COOKIES, NULL);
    exchange("again", host, "GET", "/ok", RELOAD | NO_COOKIES, NULL);
    exchange("redirect", host, "GET", "/redir", RELOAD | NO_COOKIES, NULL);
    exchange("redirect cached", host, "GET", "/redir", NO_COOKIES, NULL);
    exchange("redirect absolute", host, "GET", "/abs", RELOAD | NO_COOKIES, NULL);
    exchange("drop", host, "GET", "/drop", RELOAD | NO_COOKIES, NULL);
    Sleep(500);
    exchange("after drop", host, "GET", "/ok", RELOAD | NO_COOKIES, NULL);
    exchange("close", host, "GET", "/close", RELOAD | NO_COOKIES, NULL);
    exchange("post", host, "POST", "/ok", RELOAD | NO_COOKIES, "abcde");
    exchange("head", host, "HEAD", "/head", RELOAD | NO_COOKIES, NULL);
    label("auth");
    void *user = internet_connect(net, "127.0.0.1", PORT, "u", "p", 3, 0, 0x12);
    void *request = request_on(user, "GET", "/deny", RELOAD | NO_COOKIES, 0x22);
    send_and_drain(request, NULL);
    close_handle(request);
    close_handle(user);
}

static void urls(void) {
    label("url");
    SetLastError(MARK);
    void *opened = open_url(net, "http://127.0.0.1:38888/ok", NULL, 0, RELOAD | NO_COOKIES, 0x44);
    result("open", opened != NULL);
    drain(opened);
    close_handle(opened);
    forget(made_under);
    label("bad host");
    SetLastError(MARK);
    opened = open_url(net, "http://nosuchhost.invalid/", NULL, 0, RELOAD, 0x45);
    result("open", opened != NULL);
    forget(made_under);
}

static void contexts(void) {
    label("no context");
    void *request = request_on(host, "GET", "/ok", RELOAD | NO_COOKIES, 0);
    send_and_drain(request, NULL);
    close_handle(request);
    label("no callback");
    result("set", (DWORD)(SIZE_T)set_status(net, NULL) != 0);
    exchange("kept", host, "GET", "/ok", RELOAD | NO_COOKIES, NULL);
    void *late = internet_connect(net, "127.0.0.1", PORT, NULL, NULL, 3, 0, 0x13);
    exchange("none", late, "GET", "/ok", RELOAD | NO_COOKIES, NULL);
    set_status(net, told);
}

static void cookies(void) {
    label("cookies");
    void *local = internet_connect(net, "localhost", PORT, NULL, NULL, 3, 0, 0x14);
    exchange("set cookie", local, "GET", "/cookie/set", RELOAD, NULL);
    exchange("send cookie", local, "GET", "/cookie/get", RELOAD, NULL);
    close_handle(local);
}

static void closing(void) {
    label("close parent");
    void *connection = internet_connect(net, "127.0.0.1", PORT, NULL, NULL, 3, 0, 0x15);
    request_on(connection, "GET", "/a", RELOAD, 0x31);
    request_on(connection, "GET", "/b", RELOAD, 0x32);
    SetLastError(MARK);
    result("close", (DWORD)shut(connection));
}

static void wide(void) {
    label("wide");
    wide_strings = 1;
    static const unsigned short agent[] = {'s', 'a', 'k', 'e', ' ', 't', 'e', 's', 't', 0};
    static const unsigned short local[] = {'1', '2', '7', '.', '0', '.', '0', '.', '2', 0};
    void *second = internet_open_wide(agent, 1, NULL, NULL, 0);
    set_status_wide(second, told);
    void *connection = internet_connect_wide(second, local, PORT, NULL, NULL, 3, 0, 0x16);
    exchange("wide refused", connection, "GET", "/ok", RELOAD | NO_COOKIES, NULL);
    close_handle(second);
}

static void told_more(void *handle, DWORD status, void *info) {
    (void)handle;
    (void)status;
    (void)info;
}

static void told_done(DWORD status) {
    (void)status;
}

static void load(void) {
    load_sockets();
    HMODULE web = LoadLibraryA("wininet.dll");
    load_wininet(web);
    internet_open_wide = (Open)proc(web, "InternetOpenW");
    internet_connect_wide = (Connect)proc(web, "InternetConnectW");
    set_status_wide = (Set)proc(web, "InternetSetStatusCallbackW");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    load();
    SOCKET listening = serve_on(PORT);
    net = internet_open("sake test", 1, NULL, NULL, 0);
    callbacks();
    label("connect");
    host = internet_connect(net, "127.0.0.1", PORT, NULL, NULL, 3, 0, 0x11);
    sends();
    urls();
    contexts();
    cookies();
    closing();
    wide();
    close_socket(listening);
    ExitProcess(42);
}
