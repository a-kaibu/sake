/*
 * HttpSendRequest が送るバイトと、返事の読み方。自分のプロセスのスレッドが 127.0.0.1 で待ち受け、wininet の要求をそのまま書き出して、
 * 道筋ごとに決めた返事を返す。外とは話さない。
 */
#include "row.h"

typedef DWORD SOCKET;
typedef void *HMODULE;
typedef unsigned short WORD;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);

#define PORT 38765
#define IGNORED 0x80000000u /* INTERNET_FLAG_RELOAD */
#define UNCACHED 0x04000000u /* INTERNET_FLAG_NO_CACHE_WRITE */

typedef struct {
    WORD family;
    WORD port;
    unsigned char address[4];
    unsigned char zero[8];
} Internet;

typedef int(WINAPI *Startup)(WORD version, void *data);
typedef SOCKET(WINAPI *Make)(int family, int kind, int protocol);
typedef int(WINAPI *Bind)(SOCKET socket, const void *address, int length);
typedef int(WINAPI *Listen)(SOCKET socket, int backlog);
typedef SOCKET(WINAPI *Accept)(SOCKET socket, void *address, int *length);
typedef int(WINAPI *Send)(SOCKET socket, const char *data, int length, int flags);
typedef int(WINAPI *Recv)(SOCKET socket, char *data, int length, int flags);
typedef int(WINAPI *Close)(SOCKET socket);
typedef WORD(WINAPI *Order)(WORD value);

static Startup startup;
static Make make;
static Bind bind_to;
static Listen listen_on;
static Accept accept_from;
static Send send_to;
static Recv recv_from;
static Close close_socket;
static Order swap;

static void *HINTERNET_net;

typedef void *(WINAPI *Open)(const char *agent, DWORD type, const char *proxy, const char *bypass, DWORD flags);
typedef void *(WINAPI *Connect)(void *net, const char *host, DWORD port, const char *user, const char *password, DWORD service, DWORD flags, DWORD context);
typedef void *(WINAPI *Request)(void *connection, const char *verb, const char *path, const char *version, const char *referrer, const char **accept, DWORD flags, DWORD context);
typedef BOOL(WINAPI *SendRequest)(void *request, const char *headers, DWORD length, void *body, DWORD size);
typedef BOOL(WINAPI *Query)(void *request, DWORD info, void *buffer, DWORD *length, DWORD *index);
typedef BOOL(WINAPI *Available)(void *request, DWORD *bytes, DWORD flags, DWORD context);
typedef BOOL(WINAPI *Read)(void *request, void *buffer, DWORD length, DWORD *read);
typedef BOOL(WINAPI *Shut)(void *handle);

static Open internet_open;
static Connect internet_connect;
static Request open_request;
static SendRequest send_request;
static Query query_info;
static Available available;
static Read read_file;
static Shut close_handle;

/* 待ち受けの側が受け取った要求。返事を送る前に書き、相手のスレッドが返事を受けた後で読む。 */
static char received[8192];
static DWORD received_used;
static volatile DWORD connections;

static void note(const char *bytes, int count) {
    for (int i = 0; i < count && received_used < sizeof(received); i++) {
        received[received_used++] = bytes[i];
    }
}

static int same(const char *a, const char *b, int count) {
    for (int i = 0; i < count; i++) {
        if (a[i] != b[i]) {
            return 0;
        }
    }
    return 1;
}

static const char *answer_of(const char *path) {
    if (same(path, "/chunked ", 9)) {
        return "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Type: text/plain\r\n\r\n5\r\nhello\r\n7;x=1\r\n world!\r\n0\r\nX-Trailer: t\r\n\r\n";
    }
    if (same(path, "/close ", 7)) {
        return "HTTP/1.0 200 OK\r\nContent-Type: text/plain\r\n\r\nuntil the end";
    }
    if (same(path, "/missing ", 9)) {
        return "HTTP/1.1 404 Nothing Here\r\nContent-Length: 4\r\nX-Twice: a\r\nx-twice:   b  \r\n\r\ngone";
    }
    if (same(path, "/garbage ", 9)) {
        return "garbage\r\n\r\nbody";
    }
    return "HTTP/1.1 200 OK\r\nContent-Length: 11\r\nContent-Type: text/html; charset=utf-8\r\n\r\nplain reply";
}

static int closes(const char *path) {
    return same(path, "/close ", 7) || same(path, "/garbage ", 9);
}

/* 接続一本の要求を順に受けて返事をする。 */
static void serve(SOCKET accepted) {
    static char data[4096];
    int used = 0;
    for (;;) {
        int got = recv_from(accepted, data + used, (int)sizeof(data) - used, 0);
        if (got <= 0) {
            break;
        }
        used += got;
        int end = -1;
        for (int i = 0; i + 4 <= used; i++) {
            if (same(data + i, "\r\n\r\n", 4)) {
                end = i + 4;
                break;
            }
        }
        if (end < 0) {
            continue;
        }
        int size = 0;
        for (int i = 0; i + 16 <= end; i++) {
            if (same(data + i, "Content-Length: ", 16)) {
                for (int j = i + 16; data[j] >= '0' && data[j] <= '9'; j++) {
                    size = size * 10 + (data[j] - '0');
                }
            }
        }
        if (used < end + size) {
            continue;
        }
        note(data, end + size);
        int path = 0;
        while (path < end && data[path] != ' ') {
            path++;
        }
        const char *reply = answer_of(data + path + 1);
        int closing = closes(data + path + 1);
        send_to(accepted, reply, (int)length(reply), 0);
        used = 0;
        if (closing) {
            break;
        }
    }
    close_socket(accepted);
}

static DWORD WINAPI server(LPVOID listening) {
    for (;;) {
        SOCKET accepted = accept_from((SOCKET)(SIZE_T)listening, NULL, NULL);
        if (accepted == ~(SOCKET)0) {
            return 0;
        }
        connections++;
        serve(accepted);
    }
}

static void add_bytes(const char *bytes, DWORD count) {
    for (DWORD i = 0; i < count; i++) {
        unsigned char ch = (unsigned char)bytes[i];
        if (ch == '\r') {
            add_text("\\r");
        } else if (ch == '\n') {
            add_text("\\n");
        } else if (ch == 0) {
            add_text("\\0");
        } else {
            add((char)ch);
        }
    }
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
    if (ok) {
        query(request, 19, "status");
        query(request, 20, "reason");
        query(request, 18, "version");
        query(request, 5, "length");
        query(request, 22, "raw");
        query(request, 1, "type");
        body(request);
        query(request, 0x80000000u | 22, "sent");
    }
    SetLastError(MARK);
    result("close", close_handle(request));
}

static void *proc(HMODULE module, const char *name) {
    return GetProcAddress(module, name);
}

static void load(void) {
    HMODULE sockets = LoadLibraryA("ws2_32.dll");
    startup = (Startup)proc(sockets, "WSAStartup");
    make = (Make)proc(sockets, "socket");
    bind_to = (Bind)proc(sockets, "bind");
    listen_on = (Listen)proc(sockets, "listen");
    accept_from = (Accept)proc(sockets, "accept");
    send_to = (Send)proc(sockets, "send");
    recv_from = (Recv)proc(sockets, "recv");
    close_socket = (Close)proc(sockets, "closesocket");
    swap = (Order)proc(sockets, "htons");
    HMODULE web = LoadLibraryA("wininet.dll");
    internet_open = (Open)proc(web, "InternetOpenA");
    internet_connect = (Connect)proc(web, "InternetConnectA");
    open_request = (Request)proc(web, "HttpOpenRequestA");
    send_request = (SendRequest)proc(web, "HttpSendRequestA");
    query_info = (Query)proc(web, "HttpQueryInfoA");
    available = (Available)proc(web, "InternetQueryDataAvailable");
    read_file = (Read)proc(web, "InternetReadFile");
    close_handle = (Shut)proc(web, "InternetCloseHandle");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    load();
    static char data[512];
    startup(0x0202, data);
    SOCKET listening = make(2, 1, 6);
    Internet address = {0};
    address.family = 2;
    address.port = swap(PORT);
    address.address[0] = 127;
    address.address[3] = 1;
    add_text("bind=");
    add_number((DWORD)bind_to(listening, &address, sizeof(address)));
    add_text(" listen=");
    add_number((DWORD)listen_on(listening, 4));
    finish();
    DWORD thread = 0;
    CreateThread(NULL, 0, server, (LPVOID)(SIZE_T)listening, 0, &thread);

    HINTERNET_net = internet_open("sake test", 1, NULL, NULL, 0);
    void *connection = internet_connect(HINTERNET_net, "127.0.0.1", PORT, NULL, NULL, 3, 0, 0);
    DWORD fresh = IGNORED | UNCACHED;
    exchange(connection, "plain", "GET", "/plain", NULL, NULL, fresh);
    exchange(connection, "again", "GET", "/plain?q=a%20b", "X-Extra: 1\r\nAccept: text/*\r\n", NULL, fresh);
    exchange(connection, "cacheable", "GET", "/plain", NULL, NULL, 0);
    exchange(connection, "post", "POST", "/submit", "Content-Type: application/x-www-form-urlencoded\r\n", "a=1&b=2", fresh);
    exchange(connection, "empty post", "POST", "/submit", NULL, NULL, fresh);
    exchange(connection, "put", "PUT", "submit", NULL, "data", fresh);
    exchange(connection, "head", "HEAD", "/plain", NULL, NULL, fresh);
    exchange(connection, "chunked", "GET", "/chunked", NULL, NULL, fresh);
    exchange(connection, "missing", "GET", "/missing", NULL, NULL, fresh);
    exchange(connection, "until close", "GET", "/close", NULL, NULL, fresh);
    exchange(connection, "garbage", "GET", "/garbage", NULL, NULL, fresh);
    exchange(connection, "keep", "GET", "/plain", NULL, NULL, fresh | 0x00400000u);
    void *nothing = internet_connect(HINTERNET_net, "127.0.0.1", PORT + 1, NULL, NULL, 3, 0, 0);
    exchange(nothing, "refused", "GET", "/plain", NULL, NULL, fresh);
    close_handle(HINTERNET_net);
    close_socket(listening);
    ExitProcess(42);
}
