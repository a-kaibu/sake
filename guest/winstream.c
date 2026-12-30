/*
 * 自分の機械の中で TCP をつなぐ (ws2_32 の connect・accept・send・recv・shutdown・ioctlsocket・closesocket)。外とは話さない。
 *
 * 各呼び出しを `名前=返り値` と、呼ぶ前に 1234 を置いた最後のエラーが変われば `!エラー` で書く。選ばれる port は毎回違うので、
 * 相手と合っているかだけを書く。待つ呼び出しは、すぐ終わる場面だけで呼ぶ。
 */
#include "row.h"

typedef __UINTPTR_TYPE__ SOCKET;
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

/* 二つのソケットの番地が互いの相手の番地か。 */
static void paired(const char *label, SOCKET first, SOCKET second) {
    Internet mine, theirs;
    int length = 16;
    add_text(label);
    add('=');
    add_number((DWORD)sock_name(first, &mine, &length));
    length = 16;
    add_number((DWORD)peer_name(second, &theirs, &length));
    add(mine.port == theirs.port ? '=' : '!');
    for (int at = 0; at < 4; at++) {
        add_number(mine.address[at]);
        add('.');
    }
    add_text(mine.port == 0 ? " zero" : swap(mine.port) >= 49152 ? " high" : " low");
    finish();
}

static void accepted(const char *label, SOCKET listener, SOCKET *out_socket, int room, int no_name, int no_length) {
    static unsigned char name[32];
    for (int at = 0; at < 32; at++) {
        name[at] = 0xCC;
    }
    int length = room;
    set_error(MARK);
    SOCKET got = accept_from(listener, no_name ? NULL : name, no_length ? NULL : &length);
    int error = last_error();
    *out_socket = got;
    add_text(label);
    add('=');
    add_text(got == (SOCKET)-1 ? "invalid" : "socket");
    if (error != (int)MARK) {
        add('!');
        add_number((DWORD)error);
    }
    add_text(" length ");
    add_number((DWORD)length);
    add_text(name[0] == 0xCC ? " untouched" : " written");
    if (name[0] != 0xCC) {
        const Internet *found = (const Internet *)name;
        add_text(found->port == 0 ? " zero " : " port ");
        for (int at = 0; at < 4; at++) {
            add_number(found->address[at]);
            add('.');
        }
    }
    finish();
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

static void available(const char *label, SOCKET socket) {
    DWORD count = 0xCCCCCCCCu;
    CALL(label, control(socket, 0x4004667F, &count));
    report("  available", (int)count, (int)MARK);
}

static void pending(const char *label, SOCKET socket) {
    DWORD value = 0xCCCCCCCCu;
    int length = 4;
    CALL(label, option(socket, 0xFFFF, 0x1007, &value, &length));
    report("  so_error", (int)value, (int)MARK);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HMODULE ws2 = LoadLibraryA("ws2_32.dll");
#define LOAD(name, type, symbol) name = (type)GetProcAddress(ws2, symbol)
    Startup startup;
    LOAD(startup, Startup, "WSAStartup");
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
    const WORD port = 47200;

    heading("== connect");
    SOCKET listener = server(port, 127, 1, 5);
    SOCKET client = stream();
    CALL("accept client", accept_from(client, NULL, NULL));
    CALL("send unconnected", send_to(client, "x", 1, 0));
    got("recv unconnected", client, 8, 0);
    CALL("shutdown unconnected", shut(client, 1));
    CALL("connect", connected(client, 127, 1, port));
    CALL("connect again", connected(client, 127, 1, port));
    CALL("connect listener", connected(listener, 127, 1, port));
    CALL("listen connected", listen_on(client, 1));
    Internet again = place(127, 1, 0);
    CALL("bind connected", bind_to(client, &again, 16));
    SOCKET peer;
    accepted("accept", listener, &peer, 16, 0, 0);
    paired("client name", client, peer);
    paired("peer name", peer, client);
    paired("listener name", listener, client);

    heading("== bytes");
    CALL("send", send_to(client, "hello", 5, 0));
    Sleep(50);
    available("available", peer);
    got("peek", peer, 3, 2);
    got("recv part", peer, 3, 0);
    got("recv rest", peer, 8, 0);
    CALL("send nothing", send_to(client, "", 0, 0));
    nonblocking(peer);
    got("recv empty", peer, 8, 0);
    got("recv zero", peer, 0, 0);
    CALL("send back", send_to(peer, "world", 5, 0));
    Sleep(50);
    got("recv back", client, 64, 0);
    CALL("send length -1", send_to(client, "x", -1, 0));
    CALL("send null", send_to(client, NULL, 1, 0));
    got("recv flags", peer, 8, 0x1000);

    heading("== shutdown");
    CALL("send last", send_to(client, "bye", 3, 0));
    CALL("shutdown send", shut(client, 1));
    CALL("shutdown send again", shut(client, 1));
    CALL("send after shutdown", send_to(client, "x", 1, 0));
    Sleep(50);
    got("recv data", peer, 8, 0);
    got("recv end", peer, 8, 0);
    got("recv end again", peer, 8, 0);
    CALL("peer still sends", send_to(peer, "ok", 2, 0));
    Sleep(50);
    got("client reads", client, 8, 0);
    CALL("shutdown receive", shut(client, 0));
    got("recv after shutdown", client, 8, 0);
    CALL("shutdown both", shut(peer, 2));
    CALL("shutdown bad", shut(peer, 3));
    CALL("close client", close_socket(client));
    CALL("close peer", close_socket(peer));
    got("recv closed", client, 8, 0);

    heading("== closed by the other side");
    client = stream();
    connected(client, 127, 1, port);
    peer = accept_from(listener, NULL, NULL);
    nonblocking(client);
    CALL("close peer", close_socket(peer));
    Sleep(50);
    got("recv after close", client, 8, 0);
    CALL("send after close", send_to(client, "a", 1, 0));
    Sleep(50);
    CALL("send again", send_to(client, "b", 1, 0));
    got("recv after reset", client, 8, 0);
    CALL("shutdown after reset", shut(client, 1));
    CALL("close client", close_socket(client));

    heading("== closed with unread bytes");
    client = stream();
    connected(client, 127, 1, port);
    peer = accept_from(listener, NULL, NULL);
    send_to(client, "unread", 6, 0);
    Sleep(50);
    close_socket(peer);
    Sleep(50);
    got("recv", client, 8, 0);
    CALL("send", send_to(client, "a", 1, 0));
    got("recv again", client, 8, 0);
    close_socket(client);

    heading("== listener closed before accept");
    SOCKET brief = server(port + 1, 127, 1, 5);
    client = stream();
    CALL("connect", connected(client, 127, 1, port + 1));
    CALL("send", send_to(client, "a", 1, 0));
    CALL("close listener", close_socket(brief));
    Sleep(50);
    nonblocking(client);
    got("recv", client, 8, 0);
    close_socket(client);

    heading("== accept arguments");
    nonblocking(listener);
    SOCKET none;
    accepted("empty", listener, &none, 16, 0, 0);
    client = stream();
    connected(client, 127, 1, port);
    accepted("short", listener, &peer, 15, 0, 0);
    accepted("after short", listener, &peer, 16, 0, 0);
    close_socket(client);
    client = stream();
    connected(client, 127, 1, port);
    accepted("no length", listener, &peer, 16, 0, 1);
    accepted("after no length", listener, &peer, 16, 0, 0);
    close_socket(client);
    client = stream();
    connected(client, 127, 1, port);
    accepted("no name", listener, &peer, 16, 1, 0);
    got("accepted is nonblocking", peer, 8, 0);
    close_socket(peer);
    close_socket(client);
    client = stream();
    connected(client, 127, 1, port);
    accepted("long", listener, &peer, 32, 0, 0);
    close_socket(peer);
    close_socket(client);
    SOCKET udp = make(2, 2, 0);
    Internet any_udp = place(127, 1, 0);
    bind_to(udp, &any_udp, 16);
    CALL("accept udp", accept_from(udp, NULL, NULL));
    SOCKET idle = stream();
    CALL("accept unbound", accept_from(idle, NULL, NULL));
    bind_to(idle, &any_udp, 16);
    CALL("accept bound", accept_from(idle, NULL, NULL));
    close_socket(idle);
    close_socket(udp);

    heading("== nowhere");
    client = stream();
    DWORD start = GetTickCount();
    CALL("connect nobody", connected(client, 127, 1, port + 7));
    add_text(GetTickCount() - start > 500 ? "slow" : "fast");
    finish();
    pending("so_error", client);
    CALL("connect after failure", connected(client, 127, 1, port));
    close_socket(client);
    peer = accept_from(listener, NULL, NULL);
    close_socket(peer);
    client = stream();
    CALL("connect any", connected(client, 0, 0, port));
    CALL("connect port 0", connected(client, 127, 1, 0));
    Internet v6 = place(127, 1, port);
    v6.family = 23;
    CALL("connect family", connect_to(client, &v6, 16));
    CALL("connect short", connect_to(client, &v6, 15));
    CALL("connect null", connect_to(client, NULL, 16));
    CALL("connect other", connected(client, 127, 2, port));
    close_socket(client);

    heading("== connect without waiting");
    client = stream();
    nonblocking(client);
    CALL("connect", connected(client, 127, 1, port));
    CALL("connect again", connected(client, 127, 1, port));
    Sleep(100);
    CALL("connect later", connected(client, 127, 1, port));
    CALL("send", send_to(client, "n", 1, 0));
    pending("so_error", client);
    peer = accept_from(listener, NULL, NULL);
    close_socket(peer);
    close_socket(client);
    client = stream();
    nonblocking(client);
    start = GetTickCount();
    CALL("connect nobody", connected(client, 127, 1, port + 7));
    CALL("connect again", connected(client, 127, 1, port + 7));
    CALL("send pending", send_to(client, "n", 1, 0));
    got("recv pending", client, 8, 0);
    Sleep(3000);
    CALL("send failed", send_to(client, "n", 1, 0));
    got("recv failed", client, 8, 0);
    pending("so_error", client);
    pending("so_error again", client);
    CALL("connect later", connected(client, 127, 1, port + 7));
    close_socket(client);

    heading("== two listeners");
    SOCKET wild = server(port + 2, 0, 0, 5);
    SOCKET exact = server(port + 2, 127, 1, 5);
    client = stream();
    CALL("connect", connected(client, 127, 1, port + 2));
    nonblocking(wild);
    nonblocking(exact);
    Sleep(50);
    SOCKET none_a, none_b;
    accepted("exact", exact, &none_a, 16, 0, 0);
    accepted("wild", wild, &none_b, 16, 0, 0);
    close_socket(client);
    client = stream();
    CALL("connect other", connected(client, 127, 2, port + 2));
    Sleep(50);
    accepted("wild", wild, &none_b, 16, 0, 0);
    close_socket(client);

    heading("== full queue");
    SOCKET small = server(port + 3, 127, 1, 1);
    static SOCKET crowd[5];
    for (int at = 0; at < 5; at++) {
        crowd[at] = stream();
        nonblocking(crowd[at]);
        CALL("connect", connected(crowd[at], 127, 1, port + 3));
        Sleep(50);
    }
    Sleep(3000);
    for (int at = 0; at < 5; at++) {
        pending("so_error", crowd[at]);
        CALL("state", connected(crowd[at], 127, 1, port + 3));
    }
    nonblocking(small);
    for (int at = 0; at < 6; at++) {
        SOCKET one;
        accepted("queued", small, &one, 16, 0, 0);
        Sleep(20);
    }
    ExitProcess(42);
}
