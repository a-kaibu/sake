/*
 * wininet の URL キャッシュ: 覚える返事、返す時と問い直す時の条件、返すヘッダー、304 の重ね方、旗、覚えを捨てる要求と返事。
 */
#define CONCURRENT
#include "httpserver.h"

#define PORT 38886
#define RELOAD 0x80000000u
#define RESYNCHRONIZE 0x00000800u
#define HYPERLINK 0x00000400u
#define FROM_CACHE 0x01000000u
#define NO_CACHE_WRITE 0x04000000u

typedef void *(WINAPI *Open)(const char *agent, DWORD type, const char *proxy, const char *bypass, DWORD flags);
typedef void *(WINAPI *Connect)(void *net, const char *host, DWORD port, const char *user, const char *password, DWORD service, DWORD flags, DWORD context);
typedef void *(WINAPI *Request)(void *connection, const char *verb, const char *path, const char *version, const char *referrer, const char **accept, DWORD flags, DWORD context);
typedef BOOL(WINAPI *Send_)(void *request, const char *headers, DWORD length, const char *body, DWORD body_length);
typedef BOOL(WINAPI *Info)(void *request, DWORD level, void *buffer, DWORD *size, DWORD *index);
typedef BOOL(WINAPI *Read)(void *request, void *buffer, DWORD length, DWORD *count);
typedef BOOL(WINAPI *Available)(void *request, DWORD *count, DWORD flags, DWORD context);
typedef BOOL(WINAPI *Option)(void *handle, DWORD option, void *buffer, DWORD *size);
typedef void *(WINAPI *OpenUrl)(void *net, const char *url, const char *headers, DWORD length, DWORD flags, DWORD context);
typedef BOOL(WINAPI *Shut)(void *handle);

static Open internet_open;
static Connect internet_connect;
static Request open_request;
static Send_ send_request;
static Info query_info;
static Read read_file;
static Available query_available;
static Option query_option;
static OpenUrl open_url;
static Shut shut;
static void *net;
static void *host;
static char text[4096];

/* 道ごとに、要求を受けた数。 */
#define MOST_PATHS 96
static char paths[MOST_PATHS][64];
static DWORD hits[MOST_PATHS];

static DWORD hit(const char *path) {
    int count = 0;
    while (path[count] != ' ' && count < 63) {
        count++;
    }
    for (int i = 0; i < MOST_PATHS; i++) {
        if (hits[i] == 0) {
            for (int j = 0; j < count; j++) {
                paths[i][j] = path[j];
            }
        }
        if (same(paths[i], path, count) && paths[i][count] == 0) {
            return ++hits[i];
        }
    }
    return 0;
}

/* 返事を置く所。同じ接続の返事を送り終えるまで次の要求は来ない。 */
static char answer[4096];
static int answered;

static void put_text(const char *bytes) {
    while (*bytes != 0 && answered < (int)sizeof(answer) - 1) {
        answer[answered++] = *bytes++;
    }
    answer[answered] = 0;
}

/* 状態とヘッダーと、道の要求の数を書いた本文の返事。 */
static const char *reply(const char *status, const char *headers, DWORD number) {
    char body[4] = {'v', (char)('0' + number % 10), 0};
    answered = 0;
    put_text("HTTP/1.1 ");
    put_text(status);
    put_text("\r\nContent-Length: 2\r\n");
    put_text(headers);
    put_text("\r\n");
    put_text(body);
    return answer;
}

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

#define MAX "Cache-Control: max-age=3600\r\n"
#define OLD "Last-Modified: Sat, 05 Jan 1602 00:00:00 GMT\r\n"
#define FAR "Expires: Fri, 01 Jan 9999 00:00:00 GMT\r\n"
#define PAST "Expires: Sat, 05 Jan 1602 00:00:00 GMT\r\n"
#define NOT_MODIFIED "HTTP/1.1 304 Not Modified\r\n"

/* 覚える時に捨てるものと残すものを混ぜたヘッダー。 */
#define MANY \
    "Server: a\r\nAccept-Ranges: a\r\nAllow: a\r\nContent-Disposition: a\r\nContent-Language: a\r\nContent-Location: a\r\nContent-Type: a\r\n" \
    "ETag: a\r\nKeep-Alive: a\r\nLink: a\r\nProxy-Authenticate: a\r\nProxy-Connection: a\r\nSet-Cookie2: a\r\nUpgrade: a\r\nVary: a\r\nVia: a\r\n" \
    "WWW-Authenticate: a\r\nX-Frame-Options: a\r\nX-Content-Type-Options: a\r\nX-A: a\r\nX-A: again\r\nX-Kept: a\r\nAge: 1\r\n"
#define MERGED \
    "Server: b\r\nAllow: b\r\nContent-Disposition: b\r\nContent-Language: b\r\nContent-Type: b\r\nContent-Length: 99\r\nETag: b\r\n" \
    "Keep-Alive: b\r\nLink: b\r\nProxy-Authenticate: b\r\nUpgrade: b\r\nVary: b\r\nWWW-Authenticate: b\r\nX-Frame-Options: b\r\n" \
    "X-Content-Type-Options: b\r\nX-A: b\r\nX-New: b\r\nLocation: /b\r\n"

static const char *answer_of(const char *path) {
    int asked = carries(path, "If-Modified-Since: ") || carries(path, "If-None-Match: ");
    DWORD n = hit(path);
    if (has(path, "/max")) return reply("200 OK", MAX, n);
    if (has(path, "/far")) return reply("200 All Good", MANY FAR OLD "Cache-Control: public\r\n", n);
    if (has(path, "/merge")) return asked ? NOT_MODIFIED MERGED FAR OLD "Cache-Control: max-age=600\r\n\r\n" : reply("200 OK", MANY "Cache-Control: no-cache\r\n", n);
    if (has(path, "/nocache")) return asked ? NOT_MODIFIED "\r\n" : reply("200 OK", "Cache-Control: no-cache\r\n" OLD, n);
    if (has(path, "/zero")) return asked ? NOT_MODIFIED "\r\n" : reply("200 OK", "Cache-Control: max-age=0\r\nETag: \"z\"\r\n" OLD, n);
    if (has(path, "/changed")) return reply("200 OK", "Cache-Control: no-cache\r\nETag: \"c\"\r\n", n);
    if (has(path, "/plainnc")) return reply("200 OK", "Cache-Control: no-cache\r\n", n);
    if (has(path, "/expired")) return reply("200 OK", PAST, n);
    if (has(path, "/badexp")) return reply("200 OK", "Expires: 0\r\n", n);
    if (has(path, "/wins")) return reply("200 OK", MAX PAST, n);
    if (has(path, "/loses")) return reply("200 OK", "Cache-Control: max-age=0\r\n" FAR, n);
    if (has(path, "/shared")) return reply("200 OK", "Cache-Control: s-maxage=0, max-age=3600\r\n", n);
    if (has(path, "/aged")) return reply("200 OK", "Age: 7200\r\n" MAX, n);
    if (has(path, "/pragma")) return reply("200 OK", "Pragma: no-cache\r\n" OLD, n);
    if (has(path, "/nostore")) return reply("200 OK", "Cache-Control: no-store\r\n", n);
    if (has(path, "/vary")) return reply("200 OK", "Vary: *\r\n" MAX, n);
    if (has(path, "/404")) return reply("404 Not Found", MAX, n);
    if (has(path, "/201")) return reply("201 Created", MAX, n);
    if (has(path, "/206")) return reply("206 Partial Content", MAX "Content-Range: bytes 0-1/9\r\n", n);
    if (has(path, "/lm")) return reply("200 OK", OLD, n);
    if (has(path, "/future")) return reply("200 OK", "Last-Modified: Fri, 01 Jan 9999 00:00:00 GMT\r\n", n);
    if (has(path, "/etag")) return reply("200 OK", "ETag: \"e\"\r\n", n);
    if (has(path, "/bare")) return reply("200 OK", "", n);
    if (has(path, "/later500")) return n == 1 ? reply("200 OK", MAX, n) : reply("500 Error", "", n);
    if (has(path, "/later404")) return n == 1 ? reply("200 OK", MAX, n) : reply("404 Not Found", "", n);
    if (has(path, "/later410")) return n == 1 ? reply("200 OK", MAX, n) : reply("410 Gone", "", n);
    if (has(path, "/laterns")) return reply("200 OK", n == 1 ? MAX : "Cache-Control: no-store\r\n", n);
    if (has(path, "/own")) return asked ? NOT_MODIFIED "X-Asked: 1\r\n\r\n" : reply("200 OK", MAX, n);
    if (has(path, "/cut")) return "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n" MAX "\r\nabc";
    if (has(path, "/chunk")) return "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n" MAX "X-Y: 1\r\n\r\n2\r\nok\r\n0\r\n\r\n";
    if (has(path, "/toeof")) return "HTTP/1.1 200 OK\r\n" MAX "\r\nwhole";
    if (has(path, "/hop302max")) return reply("302 Found", "Location: /max/hopped2\r\n" MAX, n);
    if (has(path, "/hop301")) return reply("301 Moved", "Location: /max/hopped3\r\n", n);
    if (has(path, "/hop303")) return reply("303 See Other", "Location: /max/hopped4\r\n", n);
    if (has(path, "/hop307")) return reply("307 Temporary", "Location: /max/hopped5\r\n", n);
    if (has(path, "/hop308")) return reply("308 Permanent", "Location: /max/hopped6\r\n", n);
    if (has(path, "/hop")) return reply("302 Found", "Location: /max/hopped\r\n", n);
    return reply("200 OK", MAX, n);
}

static int closes(const char *path) {
    return has(path, "/cut") || has(path, "/toeof");
}

/* 受け取った要求 (無ければ覚えから返った)。 */
static void requests(void) {
    add_text("request=");
    add_bytes(received, received_used);
    finish();
    received_used = 0;
}

static int starts(const char *at, const char *word) {
    return same(at, word, (int)length(word));
}

/* 生の返事の見出し。max-age の返事の Expires は呼んだ時刻で決まるので、9999 年でも 1602 年でもなければ値を伏せる。 */
static void raw(void *request) {
    DWORD size = sizeof(text) - 1;
    if (!query_info(request, 22, text, &size, NULL)) {
        return;
    }
    text[size] = 0;
    for (DWORD i = 0; i < size; i++) {
        if (starts(text + i, "Expires: ")) {
            DWORD end = i + 9;
            while (end < size && text[end] != '\r') {
                end++;
            }
            int fixed = 0;
            for (DWORD at = i + 9; at + 4 <= end; at++) {
                fixed |= same(text + at, "9999", 4) || same(text + at, "1602", 4);
            }
            for (DWORD at = i + 9; !fixed && at < end; at++) {
                text[at] = 'x';
            }
        }
    }
    add_text("raw=");
    add_bytes(text, size);
    finish();
}

static void flags(void *request) {
    DWORD value = 0;
    DWORD size = 4;
    if (query_option(request, 23, &value, &size)) {
        add_text(" flags=");
        add_number(value);
    }
}

/* 要求を送り、状態と旗を書く。 */
static void send_to_server(const char *label, void *request, const char *headers, const char *body) {
    add_text("== ");
    add_text(label);
    finish();
    received_used = 0;
    SetLastError(MARK);
    BOOL ok = send_request(request, headers, headers != NULL ? (DWORD)-1 : 0, body, body != NULL ? length(body) : 0);
    DWORD error = GetLastError();
    add_text("send=");
    add_number((DWORD)ok);
    if (!ok) {
        add_error(error);
    }
    DWORD size = sizeof(text);
    if (query_info(request, 19, text, &size, NULL)) {
        add_text(" status=");
        add_bytes(text, size);
    }
    flags(request);
    finish();
}

/* 本文を終わりまで読んで書く。 */
static void drain(void *request) {
    add_text("body=");
    for (;;) {
        DWORD count = 0;
        if (!read_file(request, text, 1024, &count) || count == 0) {
            break;
        }
        add_bytes(text, count);
    }
    finish();
}

static void *request_on(void *connection, const char *verb, const char *path, DWORD flag) {
    return open_request(connection, verb, path, NULL, NULL, NULL, flag, 0);
}

static void with(const char *label, const char *path, DWORD flag, const char *verb, const char *headers, const char *body) {
    void *request = request_on(host, verb, path, flag);
    send_to_server(label, request, headers, body);
    drain(request);
    requests();
    shut(request);
}

static void get(const char *path, DWORD flag) {
    with(path, path, flag, "GET", NULL, NULL);
}

static void get_raw(const char *path, DWORD flag) {
    void *request = request_on(host, "GET", path, flag);
    send_to_server(path, request, NULL, NULL);
    raw(request);
    drain(request);
    requests();
    shut(request);
}

static void twice(const char *path) {
    get(path, 0);
    get(path, 0);
}

static void freshness(void) {
    static const char *const each[] = {"/max", "/plainnc", "/expired", "/badexp", "/wins", "/loses", "/shared", "/aged", "/pragma",
                                       "/nostore", "/vary", "/404", "/201", "/206", "/lm", "/future", "/etag", "/bare"};
    for (DWORD i = 0; i < sizeof(each) / sizeof(each[0]); i++) {
        twice(each[i]);
    }
}

static void headers(void) {
    get_raw("/far", 0);
    get_raw("/far", 0);
    get_raw("/merge", 0);
    get_raw("/merge", 0);
    get_raw("/merge", 0);
    get_raw("/nocache", 0);
    get_raw("/nocache", 0);
    get_raw("/zero", 0);
    get_raw("/zero", 0);
    get_raw("/chunk", 0);
    get_raw("/chunk", 0);
    twice("/changed");
    twice("/toeof");
    twice("/cut");
    get("/cut", FROM_CACHE);
}

static void flagged(void) {
    get("/none", FROM_CACHE);
    get("/expired", FROM_CACHE);
    get("/nostore", FROM_CACHE);
    get("/max", RELOAD);
    get("/max", 0);
    get("/max", FROM_CACHE | RELOAD);
    get("/max", RESYNCHRONIZE);
    get("/etag", RESYNCHRONIZE);
    get("/max", HYPERLINK);
    get("/lm", HYPERLINK);
    get("/etag", HYPERLINK);
    get("/bare", HYPERLINK);
    get("/zero", HYPERLINK);
    get("/max/unwritten", NO_CACHE_WRITE);
    get("/max/unwritten", 0);
    get("/max/unwritten", NO_CACHE_WRITE);
    get("/max/unwritten", NO_CACHE_WRITE | RELOAD);
    get("/max/unwritten", 0);
}

static void own_headers(void) {
    twice("/own");
    with("own since", "/own", 0, "GET", "If-Modified-Since: Sat, 05 Jan 1602 00:00:00 GMT", NULL);
    get("/own", 0);
    with("own match", "/max", 0, "GET", "If-None-Match: \"q\"", NULL);
    get("/max", 0);
    with("own range", "/max", 0, "GET", "Range: bytes=0-0", NULL);
    get("/max", 0);
    with("own range from cache", "/max", FROM_CACHE, "GET", "Range: bytes=0-0", NULL);
    with("own unmodified", "/max", 0, "GET", "If-Unmodified-Since: Sat, 05 Jan 1602 00:00:00 GMT", NULL);
    with("own control", "/max", 0, "GET", "Cache-Control: no-cache", NULL);
}

static void methods(void) {
    static const char *const verbs[] = {"POST", "PUT", "DELETE"};
    static const char *const targets[] = {"/max/post", "/max/put", "/max/delete"};
    for (DWORD i = 0; i < 3; i++) {
        get(targets[i], 0);
        with("empty", targets[i], 0, verbs[i], NULL, NULL);
        get(targets[i], 0);
        with("body", targets[i], 0, verbs[i], NULL, "abc");
        get(targets[i], 0);
    }
    get("/max/head", 0);
    with("head", "/max/head", 0, "HEAD", NULL, NULL);
    get("/max/head", 0);
}

/* `path` を送って `reads` バイトを一度読み、`ask` なら残りの長さを問う。 */
static void partly(const char *path, DWORD flag, DWORD reads, int ask) {
    void *request = request_on(host, "GET", path, flag);
    send_to_server(path, request, NULL, NULL);
    DWORD count = 0;
    if (reads != 0 && read_file(request, text, reads, &count)) {
        add_text("read=");
        add_bytes(text, count);
        finish();
    }
    if (ask) {
        DWORD there = 9;
        BOOL ok = query_available(request, &there, 0, 0);
        add_text("available=");
        add_number((DWORD)ok);
        add(' ');
        add_number(there);
        finish();
    }
    requests();
    shut(request);
}

static void commits(void) {
    partly("/max/unread", 0, 0, 0);
    get("/max/unread", 0);
    partly("/max/short", 0, 1, 0);
    get("/max/short", 0);
    partly("/max/exact", 0, 2, 0);
    get("/max/exact", 0);
    partly("/max/asked", 0, 2, 1);
    get("/max/asked", 0);
    partly("/max/asked", 0, 0, 1);
    partly("/chunk", 0, 0, 1);
    partly("/max/reload", 0, 100, 1);
    partly("/max/reload", RELOAD, 0, 0);
    get("/max/reload", FROM_CACHE);
    static const char *const later[] = {"/later500", "/later404", "/later410", "/laterns"};
    for (DWORD i = 0; i < 4; i++) {
        get(later[i], 0);
        get(later[i], RELOAD);
        get(later[i], FROM_CACHE);
    }
}

static void keys(void) {
    get("/max?q=A", 0);
    get("/max?q=a", 0);
    get("/max#one", 0);
    get("/max#two", 0);
    get("/hop", 0);
    get("/hop", 0);
    get("/max/hopped", 0);
    twice("/hop301");
    twice("/hop302max");
    twice("/hop303");
    twice("/hop307");
    twice("/hop308");
    void *ours = host;
    host = internet_connect(net, "localhost", PORT, NULL, NULL, 3, 0, 0);
    get("/max/name", 0);
    host = internet_connect(net, "LOCALHOST", PORT, NULL, NULL, 3, 0, 0);
    get("/max/name", 0);
    host = ours;
    get("/max/name", 0);
    void *second = internet_open("another", 1, NULL, NULL, 0);
    host = internet_connect(second, "127.0.0.1", PORT, NULL, NULL, 3, 0, 0);
    get("/max", 0);
    host = ours;
    add_text("== url");
    finish();
    received_used = 0;
    void *opened = open_url(net, "http://127.0.0.1:38886/max", NULL, 0, 0, 0);
    add_text("open=");
    add_number(opened != NULL);
    flags(opened);
    finish();
    drain(opened);
    requests();
    shut(opened);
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
    query_available = (Available)proc(web, "InternetQueryDataAvailable");
    query_option = (Option)proc(web, "InternetQueryOptionA");
    open_url = (OpenUrl)proc(web, "InternetOpenUrlA");
    shut = (Shut)proc(web, "InternetCloseHandle");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    load();
    SOCKET listening = serve_on(PORT);
    net = internet_open("sake test", 1, NULL, NULL, 0);
    host = internet_connect(net, "127.0.0.1", PORT, NULL, NULL, 3, 0, 0);
    freshness();
    headers();
    flagged();
    own_headers();
    methods();
    commits();
    keys();
    close_socket(listening);
    ExitProcess(42);
}
