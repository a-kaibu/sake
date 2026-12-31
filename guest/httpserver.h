/*
 * 自分のプロセスのスレッドが 127.0.0.1 で待ち受け、wininet の要求をそのまま書き出して、道筋ごとに決めた返事を返す。外とは話さない。
 * 使う側は answer_of (道から返事) と closes (返事の後に閉じるか) を定義する。AFTER_REPLY を定義すれば after_reply (返事の後にすること) も。
 * CONCURRENT を定義すると接続ごとのスレッドで受け、要求を受けた接続の番号を served に置く。定義しなければ接続を一本ずつ受ける。
 */
#ifndef SAKE_GUEST_HTTPSERVER_H
#define SAKE_GUEST_HTTPSERVER_H
#include "row.h"

typedef DWORD SOCKET;
typedef void *HMODULE;
typedef unsigned short WORD;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);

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

static const char *answer_of(const char *path);
static int closes(const char *path);
#ifdef AFTER_REPLY
/* 返事を送った後にすること。 */
static void after_reply(SOCKET accepted, const char *path);
#endif

/* 待ち受けの側が受け取った要求。返事を送る前に書き、相手のスレッドが返事を受けた後で読む。 */
static char received[32768];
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

static int has(const char *path, const char *name) {
    int count = (int)length(name);
    return same(path, name, count);
}

#ifdef CONCURRENT
static volatile DWORD served;
#endif

/* 接続一本の要求を順に受けて返事をする。 */
static void serve(SOCKET accepted, char *data, int room
#ifdef CONCURRENT
                  ,
                  DWORD number
#endif
) {
    int used = 0;
    for (;;) {
        int got = recv_from(accepted, data + used, room - used, 0);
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
#ifdef CONCURRENT
        served = number;
#endif
        note(data, end + size);
        int path = 0;
        while (path < end && data[path] != ' ') {
            path++;
        }
        const char *reply = answer_of(data + path + 1);
        int closing = closes(data + path + 1);
        send_to(accepted, reply, (int)length(reply), 0);
#ifdef AFTER_REPLY
        after_reply(accepted, data + path + 1);
#endif
        used = 0;
        if (closing) {
            break;
        }
    }
    close_socket(accepted);
}

#ifdef CONCURRENT
#define MOST_CONNECTIONS 32

typedef struct {
    SOCKET accepted;
    DWORD number;
    char data[4096];
} Connection;

static Connection held[MOST_CONNECTIONS];

static DWORD WINAPI serving(LPVOID connection) {
    Connection *mine = (Connection *)connection;
    serve(mine->accepted, mine->data, (int)sizeof(mine->data), mine->number);
    return 0;
}
#endif

static DWORD WINAPI server(LPVOID listening) {
    for (;;) {
        SOCKET accepted = accept_from((SOCKET)(SIZE_T)listening, NULL, NULL);
        if (accepted == ~(SOCKET)0) {
            return 0;
        }
        connections++;
#ifdef CONCURRENT
        if (connections > MOST_CONNECTIONS) {
            return 0;
        }
        Connection *next = &held[connections - 1];
        next->accepted = accepted;
        next->number = connections;
        DWORD thread = 0;
        CreateThread(NULL, 0, serving, next, 0, &thread);
#else
        static char data[4096];
        serve(accepted, data, (int)sizeof(data));
#endif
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
        } else if (ch >= 0x80) {
            add('%');
            add_number(ch);
        } else {
            add((char)ch);
        }
    }
}

static void *proc(HMODULE module, const char *name) {
    return GetProcAddress(module, name);
}

static void load_sockets(void) {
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
}

/* `port` と `port + 1` で待ち受けるスレッドを作り、初めの方の bind と listen の答えを書く。 */
static SOCKET serve_on(WORD port) {
    static char data[512];
    startup(0x0202, data);
    SOCKET first = 0;
    for (int which = 0; which < 2; which++) {
        SOCKET listening = make(2, 1, 6);
        Internet address = {0};
        address.family = 2;
        address.port = swap((WORD)(port + which));
        address.address[0] = 127;
        address.address[3] = 1;
        int bound = bind_to(listening, &address, sizeof(address));
        int heard = listen_on(listening, 4);
        if (which == 0) {
            first = listening;
            add_text("bind=");
            add_number((DWORD)bound);
            add_text(" listen=");
            add_number((DWORD)heard);
            finish();
        }
        DWORD thread = 0;
        CreateThread(NULL, 0, server, (LPVOID)(SIZE_T)listening, 0, &thread);
    }
    return first;
}

#endif
