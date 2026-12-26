/*
 * 自分の機械の中の TCP で、待つ呼び出しと待ち受けの列を測る (ws2_32 の connect・accept・send・recv・shutdown・ioctlsocket・closesocket)。外とは話さない。
 *
 * 各呼び出しを `名前=返り値` と、呼ぶ前に 1234 を置いた最後のエラーが変われば `!エラー` で書く。選ばれる port は毎回違うので、
 * 相手と合っているかだけを書く。待つ呼び出しは、すぐ終わる場面だけで呼ぶ。
 */
#include "row.h"

typedef DWORD SOCKET;
typedef void *HMODULE;
typedef unsigned short WORD;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT DWORD WINAPI GetTickCount(void);

typedef struct {
    WORD family;
    WORD port;
    unsigned char address[4];
    unsigned char zero[8];
} Internet;

typedef int(WINAPI *Startup)(WORD version, void *data);
typedef int(WINAPI *Error)(void);
typedef void(WINAPI *SetError)(int error);
typedef SOCKET(WINAPI *Make)(int family, int kind, int protocol);
typedef int(WINAPI *Close)(SOCKET socket);
typedef int(WINAPI *Bind)(SOCKET socket, const void *address, int length);
typedef int(WINAPI *Listen)(SOCKET socket, int backlog);
typedef SOCKET(WINAPI *Accept)(SOCKET socket, void *address, int *length);
typedef int(WINAPI *Name)(SOCKET socket, void *address, int *length);
typedef int(WINAPI *Send)(SOCKET socket, const char *data, int length, int flags);
typedef int(WINAPI *Recv)(SOCKET socket, char *data, int length, int flags);
typedef int(WINAPI *Shutdown)(SOCKET socket, int how);
typedef int(WINAPI *Control)(SOCKET socket, long command, DWORD *argument);
typedef int(WINAPI *Option)(SOCKET socket, int level, int name, void *value, int *length);
typedef WORD(WINAPI *Order)(WORD value);

static Error last_error;
static SetError set_error;
static Make make;
static Close close_socket;
static Bind bind_to;
static Listen listen_on;
static Accept accept_from;
static int(WINAPI *connect_to)(SOCKET socket, const void *address, int length);
static Name sock_name;
static Name peer_name;
static Send send_to;
static Recv recv_from;
static Shutdown shut;
static Control control;
static Option option;
static Order swap;

static void report(const char *label, int value, int error) {
    add_text(label);
    add('=');
    add_number((DWORD)value);
    if (error != (int)MARK) {
        add('!');
        add_number((DWORD)error);
    }
    finish();
}

#define CALL(label, expression)                \
    do {                                       \
        set_error(MARK);                       \
        int got_ = (int)(expression);          \
        report(label, got_, last_error());     \
    } while (0)

static void heading(const char *text) {
    add_text(text);
    finish();
}

static Internet place(unsigned char a, unsigned char d, WORD port) {
    Internet made = {2, 0, {a, 0, 0, d}, {0}};
    made.port = swap(port);
    return made;
}

static SOCKET stream(void) {
    return make(2, 1, 0);
}

static SOCKET server(WORD port, unsigned char first, unsigned char last, int backlog) {
    SOCKET made = stream();
    Internet here = place(first, last, port);
    bind_to(made, &here, 16);
    listen_on(made, backlog);
    return made;
}

static void nonblocking(SOCKET socket) {
    DWORD on = 1;
    control(socket, (long)0x8004667E, &on);
}

static int connected(SOCKET socket, unsigned char first, unsigned char last, WORD port) {
    Internet to = place(first, last, port);
    return connect_to(socket, &to, 16);
}



static char buffer[65536];

static void got(const char *label, SOCKET socket, int length, int flags) {
    for (int at = 0; at < 16; at++) {
        buffer[at] = '-';
    }
    set_error(MARK);
    int count = recv_from(socket, buffer, length, flags);
    int error = last_error();
    add_text(label);
    add('=');
    add_number((DWORD)count);
    if (error != (int)MARK) {
        add('!');
        add_number((DWORD)error);
    }
    add(' ');
    for (int at = 0; at < 8; at++) {
        add(buffer[at] >= ' ' ? buffer[at] : '?');
    }
    finish();
}



IMPORT void *WINAPI CreateThread(void *attributes, DWORD stack, DWORD(WINAPI *start)(void *), void *argument, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(void *handle, DWORD ms);

typedef int(WINAPI *Cleanup)(void);
static Startup startup;
static Cleanup cleanup;
static SOCKET other;
static const WORD port = 47300;

static DWORD WINAPI later_send(void *argument) {
    Sleep(200);
    send_to(other, "late", 4, 0);
    return (DWORD)argument;
}

static DWORD WINAPI later_close(void *argument) {
    Sleep(200);
    close_socket(other);
    return (DWORD)argument;
}

static DWORD WINAPI later_shutdown_peer(void *argument) {
    Sleep(200);
    shut(other, 1);
    return (DWORD)argument;
}

static DWORD WINAPI later_connect(void *argument) {
    Sleep(200);
    connected(other, 127, 1, port);
    return (DWORD)argument;
}

static void threaded(DWORD(WINAPI *body)(void *)) {
    DWORD id;
    CreateThread(NULL, 0, body, NULL, 0, &id);
}

static void elapsed(DWORD start) {
    add_text(GetTickCount() - start >= 150 ? "waited" : "immediately");
    finish();
}

static void pair(SOCKET listener, SOCKET *client, SOCKET *peer) {
    *client = stream();
    connected(*client, 127, 1, port);
    *peer = accept_from(listener, NULL, NULL);
}

static void queue(int backlog) {
    add_text("== backlog ");
    add_number((DWORD)backlog);
    finish();
    SOCKET small = server((WORD)(port + 10 + (backlog & 15)), 127, 1, backlog);
    static SOCKET crowd[8];
    for (int at = 0; at < 8; at++) {
        crowd[at] = stream();
        nonblocking(crowd[at]);
        connected(crowd[at], 127, 1, (WORD)(port + 10 + (backlog & 15)));
        Sleep(20);
    }
    Sleep(3000);
    nonblocking(small);
    int count = 0;
    while (accept_from(small, NULL, NULL) != 0xFFFFFFFFu) {
        count++;
    }
    add_text("queued ");
    add_number((DWORD)count);
    finish();
    for (int at = 0; at < 8; at++) {
        close_socket(crowd[at]);
    }
    close_socket(small);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HMODULE ws2 = LoadLibraryA("ws2_32.dll");
#define LOAD(name, type, symbol) name = (type)GetProcAddress(ws2, symbol)
    LOAD(startup, Startup, "WSAStartup");
    LOAD(cleanup, Cleanup, "WSACleanup");
    LOAD(last_error, Error, "WSAGetLastError");
    LOAD(set_error, SetError, "WSASetLastError");
    LOAD(make, Make, "socket");
    LOAD(close_socket, Close, "closesocket");
    LOAD(bind_to, Bind, "bind");
    LOAD(listen_on, Listen, "listen");
    LOAD(accept_from, Accept, "accept");
    connect_to = (int(WINAPI *)(SOCKET, const void *, int))GetProcAddress(ws2, "connect");
    LOAD(sock_name, Name, "getsockname");
    LOAD(peer_name, Name, "getpeername");
    LOAD(send_to, Send, "send");
    LOAD(recv_from, Recv, "recv");
    LOAD(shut, Shutdown, "shutdown");
    LOAD(control, Control, "ioctlsocket");
    LOAD(option, Option, "getsockopt");
    LOAD(swap, Order, "htons");

    static unsigned char data[512];
    startup(0x0202, data);
    SOCKET listener = server(port, 127, 1, 5);
    SOCKET client, peer, got_socket;
    DWORD start;

    heading("== recv waits");
    pair(listener, &client, &peer);
    other = client;
    start = GetTickCount();
    threaded(later_send);
    got("recv", peer, 8, 0);
    elapsed(start);
    other = client;
    start = GetTickCount();
    threaded(later_shutdown_peer);
    got("recv at end", peer, 8, 0);
    elapsed(start);
    close_socket(client);
    close_socket(peer);

    pair(listener, &client, &peer);
    other = client;
    start = GetTickCount();
    threaded(later_close);
    got("recv peer closed", peer, 8, 0);
    elapsed(start);
    close_socket(peer);

    pair(listener, &client, &peer);
    other = peer;
    start = GetTickCount();
    threaded(later_close);
    got("recv own closed", peer, 8, 0);
    elapsed(start);
    close_socket(client);

    pair(listener, &client, &peer);
    send_to(client, "ab", 2, 0);
    Sleep(50);
    start = GetTickCount();
    got("recv some", peer, 8, 0);
    elapsed(start);
    other = client;
    send_to(client, "cd", 2, 0);
    Sleep(50);
    threaded(later_send);
    start = GetTickCount();
    got("recv all", peer, 6, 8);
    elapsed(start);
    close_socket(client);
    close_socket(peer);

    heading("== accept waits");
    other = stream();
    start = GetTickCount();
    threaded(later_connect);
    got_socket = accept_from(listener, NULL, NULL);
    add_text(got_socket == 0xFFFFFFFFu ? "invalid " : "socket ");
    elapsed(start);
    close_socket(got_socket);
    close_socket(other);
    other = server(port + 1, 127, 1, 5);
    start = GetTickCount();
    threaded(later_close);
    CALL("accept closed", accept_from(other, NULL, NULL));
    elapsed(start);

    heading("== blocked in nobody");
    client = stream();
    other = client;
    start = GetTickCount();
    threaded(later_close);
    CALL("connect closed", connected(client, 127, 1, port + 7));
    elapsed(start);

    heading("== large");
    pair(listener, &client, &peer);
    nonblocking(client);
    DWORD total = 0;
    int sent = 1;
    while (sent > 0 && total < 0x2000000) {
        sent = send_to(client, buffer, sizeof(buffer), 0);
        if (sent > 0) {
            total += (DWORD)sent;
        }
    }
    int error = last_error();
    add_text("stopped ");
    add_number((DWORD)sent);
    add('!');
    add_number((DWORD)error);
    add_text(total >= 0x2000000 ? " unlimited" : total > 0x100000 ? " over 1M" : total >= 0x10000 ? " 64K or more" : " less");
    finish();
    close_socket(client);
    close_socket(peer);

    queue(0);
    queue(1);
    queue(2);
    queue(5);
    queue(0x7FFFFFFF);

    heading("== cleanup wakes");
    pair(listener, &client, &peer);
    ExitProcess(42);
}
