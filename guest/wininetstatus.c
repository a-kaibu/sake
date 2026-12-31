/*
 * wininet の状態の知らせ (InternetSetStatusCallback): 呼ぶ順と中身、呼び出し側の値、手続きの引き継ぎ、W の手続き、閉じる順。
 */
#define CONCURRENT
#include "httpserver.h"

#define PORT 38888
#define RELOAD 0x80000000u
#define NO_COOKIES 0x00080000u

IMPORT void WINAPI Sleep(DWORD milliseconds);

typedef void(WINAPI *Status)(void *handle, DWORD context, DWORD status, void *info, DWORD length);
typedef void *(WINAPI *Open)(const void *agent, DWORD type, const void *proxy, const void *bypass, DWORD flags);
typedef void *(WINAPI *Connect)(void *net, const void *host, DWORD port, const void *user, const void *password, DWORD service, DWORD flags, DWORD context);
typedef void *(WINAPI *Request)(void *connection, const char *verb, const char *path, const char *version, const char *referrer, const char **accept, DWORD flags, DWORD context);
typedef BOOL(WINAPI *Send_)(void *request, const char *headers, DWORD length, const char *body, DWORD body_length);
typedef BOOL(WINAPI *Read)(void *request, void *buffer, DWORD length, DWORD *count);
typedef void *(WINAPI *OpenUrl)(void *net, const char *url, const char *headers, DWORD length, DWORD flags, DWORD context);
typedef BOOL(WINAPI *Shut)(void *handle);
typedef Status(WINAPI *Set)(void *handle, Status callback);

static Open internet_open;
static Open internet_open_wide;
static Connect internet_connect;
static Connect internet_connect_wide;
static Request open_request;
static Send_ send_request;
static Read read_file;
static OpenUrl open_url;
static Shut shut;
static Set set_status;
static Set set_status_wide;
static void *net;
static void *host;
static char text[1024];

/* 現れた順にハンドルに番号を付ける。 */
static void *seen[64];
static DWORD seen_used;
static int wide_strings;

/* 閉じた番号は次のハンドルに使う (Windows は閉じたハンドルの値を使い回す)。 */
static void name(void *handle) {
    DWORD i = 0;
    while (i < seen_used && seen[i] != handle) {
        i++;
    }
    if (i == seen_used) {
        i = 0;
        while (i < seen_used && seen[i] != NULL) {
            i++;
        }
        if (i == seen_used && seen_used < 64) {
            seen_used++;
        }
        seen[i] = handle;
    }
    add('h');
    add_number(i + 1);
}

static void forget(void *handle) {
    for (DWORD i = 0; i < seen_used; i++) {
        if (seen[i] == handle) {
            seen[i] = NULL;
        }
    }
}

/* 知らせの中身: ハンドル (60・70)、数 (31・41・320・321・327)、文字 (10・11・20・21・110)。 */
/* InternetOpenUrl が作る接続は、URL のハンドルを閉じると一緒に閉じる。 */
static void *made_under;

static BOOL close_handle(void *handle) {
    BOOL closed = shut(handle);
    DWORD error = GetLastError();
    forget(handle);
    SetLastError(error);
    return closed;
}

static void WINAPI told(void *handle, DWORD context, DWORD status, void *info, DWORD length) {
    if (status == 60) {
        made_under = handle;
    }
    add_text("  cb=");
    add_number(status);
    add(' ');
    name(handle);
    add_text(" context=");
    add_number(context);
    add_text(" length=");
    add_number(length);
    if (info != NULL && length != 0) {
        add(' ');
        if (status == 60 || status == 70) {
            name(*(void **)info);
        } else if (status == 10 || status == 11 || status == 20 || status == 21 || status == 110) {
            add_bytes((const char *)info, wide_strings && (status == 10 || status == 110) ? length * 2 : length);
        } else {
            for (DWORD i = 0; i < length / 4; i++) {
                add_number(((const DWORD *)info)[i]);
                add(',');
            }
        }
    }
    finish();
    if (status == 70) {
        forget(handle);
    }
}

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

static void label(const char *what) {
    add_text("== ");
    add_text(what);
    finish();
    received_used = 0;
}

/* 呼び出しの結果と最後のエラー。 */
static void result(const char *what, DWORD value) {
    DWORD error = GetLastError();
    add_text(what);
    add('=');
    add_number(value);
    add_error(value != 0 ? MARK : error);
    finish();
}

static void drain(void *request) {
    add_text("body=");
    finish();
    for (;;) {
        DWORD count = 0;
        if (!read_file(request, text, 1024, &count) || count == 0) {
            break;
        }
        add_bytes(text, count);
        finish();
    }
}

static void *request_on(void *connection, const char *verb, const char *path, DWORD flag, DWORD context) {
    SetLastError(MARK);
    void *request = open_request(connection, verb, path, NULL, NULL, NULL, flag, context);
    result("request", request != NULL);
    return request;
}

/* 送れたら本文を読み切る。 */
static void send_and_drain(void *request, const char *body) {
    SetLastError(MARK);
    BOOL sent = send_request(request, NULL, 0, body, body != NULL ? length(body) : 0);
    result("send", (DWORD)sent);
    if (sent) {
        drain(request);
    }
}

/* 要求を作り、送り、本文を読み切って閉じる。 */
static void exchange(const char *what, void *connection, const char *verb, const char *path, DWORD flag, const char *body) {
    label(what);
    void *request = request_on(connection, verb, path, flag, 0x22);
    send_and_drain(request, body);
    close_handle(request);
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

static void load(void) {
    load_sockets();
    HMODULE web = LoadLibraryA("wininet.dll");
    internet_open = (Open)proc(web, "InternetOpenA");
    internet_open_wide = (Open)proc(web, "InternetOpenW");
    internet_connect = (Connect)proc(web, "InternetConnectA");
    internet_connect_wide = (Connect)proc(web, "InternetConnectW");
    open_request = (Request)proc(web, "HttpOpenRequestA");
    send_request = (Send_)proc(web, "HttpSendRequestA");
    read_file = (Read)proc(web, "InternetReadFile");
    open_url = (OpenUrl)proc(web, "InternetOpenUrlA");
    shut = (Shut)proc(web, "InternetCloseHandle");
    set_status = (Set)proc(web, "InternetSetStatusCallbackA");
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
