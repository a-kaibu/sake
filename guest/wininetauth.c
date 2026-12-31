/*
 * wininet の HTTP の認証: Basic と Digest の問いへの答え、覚えた利用者と合言葉、先に付ける道、ハンドルの利用者と合言葉。
 */
#define CONCURRENT
#include "httpserver.h"

#define PORT 38885
#define FRESH 0x84000000u /* INTERNET_FLAG_RELOAD | INTERNET_FLAG_NO_CACHE_WRITE */
#define NO_AUTH 0x00040000u
#define HEADERS_SENT 0x80000016u /* HTTP_QUERY_FLAG_REQUEST_HEADERS | HTTP_QUERY_RAW_HEADERS_CRLF */

typedef void *(WINAPI *Open)(const char *agent, DWORD type, const char *proxy, const char *bypass, DWORD flags);
typedef void *(WINAPI *Connect)(void *net, const char *host, DWORD port, const char *user, const char *password, DWORD service, DWORD flags, DWORD context);
typedef void *(WINAPI *Request)(void *connection, const char *verb, const char *path, const char *version, const char *referrer, const char **accept, DWORD flags, DWORD context);
typedef BOOL(WINAPI *Send_)(void *request, const char *headers, DWORD length, const char *body, DWORD body_length);
typedef BOOL(WINAPI *Info)(void *request, DWORD level, void *buffer, DWORD *size, DWORD *index);
typedef BOOL(WINAPI *Read)(void *request, void *buffer, DWORD length, DWORD *count);
typedef BOOL(WINAPI *Option)(void *handle, DWORD option, void *buffer, DWORD *size);
typedef BOOL(WINAPI *SetOption)(void *handle, DWORD option, const void *buffer, DWORD length);
typedef void *(WINAPI *OpenUrl)(void *net, const char *url, const char *headers, DWORD length, DWORD flags, DWORD context);
typedef BOOL(WINAPI *Shut)(void *handle);
typedef BOOL(WINAPI *SetCookie)(const char *url, const char *name, const char *data);

static Open internet_open;
static Connect internet_connect;
static Request open_request;
static Send_ send_request;
static Info query_info;
static Read read_file;
static Option query_option;
static SetOption set_option;
static OpenUrl open_url;
static SetCookie set_cookie;
static Shut shut;
static void *net;
static char text[4096];

#define OK_REPLY "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok"
#define DENY(challenge) "HTTP/1.1 401 Unauthorized\r\n" challenge "Content-Length: 6\r\n\r\ndenied"
#define BASIC(realm) "WWW-Authenticate: Basic realm=\"" realm "\"\r\n"
#define DIGEST(fields) "WWW-Authenticate: Digest " fields "\r\n"

/* 要求の見出しの中 (空の行まで) に name がある。 */
static int carries(const char *head, const char *name) {
    int count = (int)length(name);
    for (const char *at = head; !same(at, "\r\n\r\n", 4); at++) {
        if (same(at, name, count)) {
            return 1;
        }
    }
    return 0;
}

static const char *answer_of(const char *path) {
    int basic = carries(path, "Authorization: Basic ");
    int bob = carries(path, "Authorization: Basic Ym9iOnB3\r\n"); /* bob:pw */
    int digest = carries(path, "Authorization: Digest ");
    if (has(path, "/b/")) return bob ? OK_REPLY : DENY(BASIC("one"));
    if (has(path, "/c/")) return bob ? OK_REPLY : DENY(BASIC("two"));
    if (has(path, "/l/")) return bob ? OK_REPLY : DENY(BASIC("lazy"));
    if (has(path, "/nf/")) return basic ? "HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\n\r\nno" : DENY(BASIC("lost"));
    if (has(path, "/again/")) return DENY(BASIC("lost"));
    if (has(path, "/d0/")) return digest ? OK_REPLY : DENY(DIGEST("realm=\"d0\", nonce=\"abc123\""));
    if (has(path, "/dm/")) return digest ? OK_REPLY : DENY(DIGEST("realm=\"dm\", nonce=\"n4\", algorithm=MD5, opaque=\"op\""));
    if (has(path, "/dq/")) return digest ? OK_REPLY : DENY(DIGEST("realm=\"dq\", nonce=\"n1\", qop=\"auth,auth-int\""));
    if (has(path, "/ds/")) return digest ? OK_REPLY : DENY(DIGEST("realm=\"ds\", nonce=\"n2\", qop=\"auth\", algorithm=MD5-sess"));
    if (has(path, "/stale/")) {
        if (carries(path, "nonce=\"s2\"")) return OK_REPLY;
        if (digest) return DENY(DIGEST("realm=\"st\", nonce=\"s2\", qop=\"auth\", stale=true"));
        return DENY(DIGEST("realm=\"st\", nonce=\"s1\", qop=\"auth\""));
    }
    if (has(path, "/both/")) return digest ? OK_REPLY : DENY(BASIC("plain") DIGEST("realm=\"better\", nonce=\"n5\", qop=\"auth\""));
    if (has(path, "/sha/")) return DENY(DIGEST("realm=\"sha\", nonce=\"n3\", qop=\"auth\", algorithm=SHA-256"));
    if (has(path, "/foo/")) return DENY("WWW-Authenticate: Foo realm=\"f\"\r\n");
    if (has(path, "/comb/")) return DENY("WWW-Authenticate: Foo x, Basic realm=\"cb\"\r\n");
    if (has(path, "/lower/")) return basic ? OK_REPLY : DENY("WWW-Authenticate: basic realm=lw\r\n");
    if (has(path, "/proxy/")) return "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"px\"\r\nContent-Length: 6\r\n\r\ndenied";
    if (has(path, "/redir/")) return basic ? "HTTP/1.1 302 Found\r\nLocation: /after/x\r\nContent-Length: 0\r\n\r\n" : DENY(BASIC("redir"));
    if (has(path, "/after/")) return basic ? OK_REPLY : DENY(BASIC("after"));
    return OK_REPLY;
}

static int closes(const char *path) {
    (void)path;
    return 0;
}

/* 受け取った要求。cnonce のある応答は呼ぶたびに違うので、cnonce と response の値を伏せる。 */
static void requests(void) {
    int random = 0;
    for (DWORD i = 0; i + 8 < received_used; i++) {
        random |= same(received + i, "cnonce=\"", 8);
    }
    for (DWORD i = 0; random && i + 10 < received_used; i++) {
        DWORD skip = same(received + i, "cnonce=\"", 8) ? 8 : same(received + i, "response=\"", 10) ? 10 : 0;
        for (DWORD at = i + skip; skip != 0 && at < received_used && received[at] != '"'; at++) {
            received[at] = 'x';
        }
    }
    add_text("connection=");
    add_number(received_used != 0 ? served : 0);
    add_text(" request=");
    add_bytes(received, received_used);
    finish();
    received_used = 0;
}

static void *connection(const char *user, const char *password) {
    return internet_connect(net, "127.0.0.1", PORT, user, password, 3, 0, 0);
}

static void *request_on(void *from, const char *path) {
    return open_request(from, "GET", path, NULL, NULL, NULL, FRESH, 0);
}

static void send_with(const char *label, void *request, const char *headers, const char *body) {
    add_text("== ");
    add_text(label);
    finish();
    received_used = 0;
    SetLastError(MARK);
    BOOL ok = send_request(request, headers, headers != NULL ? (DWORD)-1 : 0, body, body != NULL ? length(body) : 0);
    DWORD error = GetLastError();
    add_text("send=");
    add_number((DWORD)ok);
    add_error(error);
    DWORD size = sizeof(text);
    if (query_info(request, 19, text, &size, NULL)) {
        add_text(" status=");
        add_bytes(text, size);
    }
    DWORD count = 0;
    if (read_file(request, text, sizeof(text), &count)) {
        add_text(" body=");
        add_bytes(text, count);
    }
    finish();
    requests();
}

static void send(const char *label, void *request) {
    send_with(label, request, NULL, NULL);
}

/* 401 を返した要求のハンドルは接続を持ち続けるので、読んだら閉じる。 */
static void send_once(const char *label, void *request) {
    send(label, request);
    shut(request);
}

static void get(const char *label, void *from, const char *path) {
    send_once(label, request_on(from, path));
}

static void option(const char *label, void *handle, DWORD id) {
    DWORD size = sizeof(text);
    SetLastError(MARK);
    BOOL ok = query_option(handle, id, text, &size);
    DWORD error = GetLastError();
    add_text(label);
    add('=');
    add_number((DWORD)ok);
    add_error(error);
    add_text(" size=");
    add_number(size);
    if (ok) {
        add_text(" ");
        add_bytes(text, size);
    }
    finish();
}

static void set_login(const char *label, void *handle, DWORD id, const char *value) {
    SetLastError(MARK);
    BOOL ok = set_option(handle, id, value, length(value));
    DWORD error = GetLastError();
    add_text(label);
    add('=');
    add_number((DWORD)ok);
    add_error(error);
    finish();
}

static void remembering(void) {
    void *bob = connection("bob", "pw");
    void *nobody = connection(NULL, NULL);
    get("first", bob, "/b/dir/1?q=/z/");
    get("below", nobody, "/b/dir/2");
    get("deeper", nobody, "/b/dir/deep/3");
    get("same realm", nobody, "/b/other/4");
    get("other realm", nobody, "/c/dir/5");
    get("used login", bob, "/c/dir/6");

    void *bad = connection("bob", "bad");
    get("wrong", bad, "/c/x/1");
    get("wrong again", bad, "/c/x/2");
    get("wrong cached", nobody, "/c/x/3");

    void *al = connection("al", "xx");
    get("override", al, "/b/dir/7");
    get("overridden", bob, "/b/dir/8");
    void *again = connection("bob", "pw");
    get("restored", again, "/b/dir/9");
    get("user only", connection("bob", NULL), "/c/y/1");

    get("not found", connection("bob", "pw"), "/nf/a/1");
    get("after not found", nobody, "/nf/a/2");
    get("denied twice", connection("bob", "pw"), "/again/a/1");
    get("after denial", nobody, "/again/a/2");
}

static void handles(void) {
    void *nobody = connection(NULL, NULL);
    void *request = request_on(nobody, "/l/a/1");
    send("lazy", request);
    set_login("set user", request, 28, "bob");
    send("lazy user only", request);
    set_login("set password", request, 29, "pw");
    option("request user", request, 28);
    option("request password", request, 29);
    option("connection user", nobody, 28);
    send("lazy both", request);
    DWORD size = sizeof(text);
    if (query_info(request, HEADERS_SENT, text, &size, NULL)) {
        add_bytes(text, size);
        finish();
    }
    send_once("lazy resent", request);

    void *later = connection(NULL, NULL);
    void *second = request_on(later, "/l/b/1");
    set_login("connection set user", later, 28, "bob");
    set_login("connection set password", later, 29, "pw");
    option("inherited user", second, 28);
    option("inherited password", second, 29);
    send_once("set on connection", second);
}

static void variants(void) {
    void *bob = connection("bob", "pw");
    void *request = open_request(bob, "POST", "/b/post/1", NULL, NULL, NULL, FRESH, 0);
    send_with("post", request, NULL, "abc");
    send_with("post again", request, NULL, "abc");
    shut(request);
    void *own = request_on(bob, "/b/post/2");
    send_with("own header", own, "Authorization: Basic eDp5\r\nX-A: 1", NULL);
    shut(own);
    own = request_on(connection(NULL, NULL), "/own/1");
    send_with("own header alone", own, "Authorization: Basic eDp5", NULL);
    shut(own);
    void *silent = open_request(bob, "GET", "/b/post/3", NULL, NULL, NULL, FRESH | NO_AUTH, 0);
    send("no auth", silent);
    send_once("no auth again", silent);
    set_cookie("http://127.0.0.1:38885/b/post/", NULL, "c=1");
    get("cookie order", bob, "/b/post/4");
}

static void digests(void) {
    static const char *const paths[] = {"/d0/a", "/dm/a", "/dq/a?x=1", "/ds/a", "/stale/a", "/both/a", "/sha/a", "/foo/a", "/comb/a", "/lower/a", "/proxy/a", "/redir/a"};
    static const char *const next[] = {"/d0/b", "/dm/b", "/dq/b", "/ds/b", "/stale/b", "/both/b", "/sha/b", "/foo/b", "/comb/b", "/lower/b", "/proxy/b", "/after/y"};
    for (DWORD i = 0; i < sizeof(paths) / sizeof(paths[0]); i++) {
        void *bob = connection("bob", "pw");
        get(paths[i], bob, paths[i]);
        get(next[i], connection(NULL, NULL), next[i]);
    }
}

static void by_url(void) {
    static const char *const urls[] = {"http://127.0.0.1:38885/u/none/b", "http://bob:pw@127.0.0.1:38885/b/url/1"};
    for (DWORD i = 0; i < 2; i++) {
        add_text("== ");
        add_text(urls[i]);
        finish();
        received_used = 0;
        SetLastError(MARK);
        void *opened = open_url(net, urls[i], NULL, 0, FRESH, 0);
        add_text("open=");
        add_number(opened != NULL);
        finish();
        requests();
        option("url user", opened, 28);
        shut(opened);
    }
}

static void load(void) {
    load_sockets();
    HMODULE web = LoadLibraryA("wininet.dll");
    internet_open = (Open)proc(web, "InternetOpenA");
    internet_connect = (Connect)proc(web, "InternetConnectA");
    open_request = (Request)proc(web, "HttpOpenRequestA");
    send_request = (Send_)proc(web, "HttpSendRequestA");
    query_info = (Info)proc(web, "HttpQueryInfoA");
    read_file = (Read)proc(web, "InternetReadFile");
    query_option = (Option)proc(web, "InternetQueryOptionA");
    set_option = (SetOption)proc(web, "InternetSetOptionA");
    open_url = (OpenUrl)proc(web, "InternetOpenUrlA");
    set_cookie = (SetCookie)proc(web, "InternetSetCookieA");
    shut = (Shut)proc(web, "InternetCloseHandle");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    load();
    SOCKET listening = serve_on(PORT);
    net = internet_open("sake test", 1, NULL, NULL, 0);
    remembering();
    handles();
    variants();
    digests();
    by_url();
    close_socket(listening);
    ExitProcess(42);
}
