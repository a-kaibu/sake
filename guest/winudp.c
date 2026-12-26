/*
 * 自分の機械の中の UDP (ws2_32 の sendto・recvfrom・connect・send・recv・select・ioctlsocket)。外とは話さない。
 *
 * 各呼び出しを `名前=返り値` と、呼ぶ前に 1234 を置いた最後のエラーが変われば `!エラー` で書く。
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
static int(WINAPI *connect_to)(SOCKET socket, const void *address, int length);
static Name sock_name;
static Send send_data;
static Recv recv_data;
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

typedef int(WINAPI *SendTo)(SOCKET socket, const char *data, int length, int flags, const void *to, int to_length);
typedef int(WINAPI *RecvFrom)(SOCKET socket, char *data, int length, int flags, void *from, int *from_length);

static SendTo send_to;
static RecvFrom recv_from;
static char buffer[70000];
static WORD ports[4];

static SOCKET datagram(void) {
    return make(2, 2, 0);
}

static void nonblocking(SOCKET socket) {
    DWORD on = 1;
    control(socket, (long)0x8004667E, &on);
}

/* ソケット `socket` の番地を 0.0.0.0 か 127.0.0.1 と port の有無で書く。 */
static WORD named(const char *label, SOCKET socket) {
    Internet mine;
    int length = 16;
    add_text(label);
    add('=');
    set_error(MARK);
    int got = sock_name(socket, &mine, &length);
    add_number((DWORD)got);
    if (got != 0) {
        add('!');
        add_number((DWORD)last_error());
        finish();
        return 0;
    }
    add(' ');
    add_number(mine.address[0]);
    add('.');
    add_number(mine.address[3]);
    add_text(mine.port == 0 ? " zero" : swap(mine.port) >= 49152 ? " high" : " low");
    finish();
    return swap(mine.port);
}

/* recvfrom の答えと、番地の入れ物と長さの変わり方。`from` は送り手の番号。 */
static void taken(const char *label, SOCKET socket, int length, int flags, int room, int no_name) {
    static unsigned char name[32];
    for (int at = 0; at < 32; at++) {
        name[at] = 0xCC;
    }
    for (int at = 0; at < 8; at++) {
        buffer[at] = '.';
    }
    int room_left = room;
    set_error(MARK);
    int got = recv_from(socket, buffer, length, flags, no_name ? NULL : name, no_name ? NULL : &room_left);
    int error = last_error();
    add_text(label);
    add('=');
    add_number((DWORD)got);
    if (error != (int)MARK) {
        add('!');
        add_number((DWORD)error);
    }
    add(' ');
    for (int at = 0; at < 6; at++) {
        add(buffer[at] >= 32 && buffer[at] < 127 ? buffer[at] : '?');
    }
    if (!no_name) {
        add_text(" length ");
        add_number((DWORD)room_left);
        if (name[0] == 0xCC) {
            add_text(" untouched");
        } else {
            const Internet *found = (const Internet *)name;
            add(' ');
            add_number(found->address[0]);
            add('.');
            add_number(found->address[3]);
            int who = 9;
            for (int at = 0; at < 4; at++) {
                if (ports[at] != 0 && swap(found->port) == ports[at]) {
                    who = at;
                }
            }
            add_text(" from ");
            add_number((DWORD)who);
            if (who == 9) {
                add_text(found->port == 0 ? " zero" : swap(found->port) == 9 ? " nine" : " other");
            }
        }
    }
    finish();
}

static int sent(SOCKET socket, const char *data, int length, int flags, unsigned char first, unsigned char last, WORD port) {
    Internet to = place(first, last, port);
    return send_to(socket, data, length, flags, &to, 16);
}

static void available(const char *label, SOCKET socket) {
    DWORD waiting = 99;
    set_error(MARK);
    int got = control(socket, 0x4004667F, &waiting);
    add_text(label);
    add('=');
    add_number((DWORD)got);
    add(' ');
    add_number(waiting);
    finish();
}

static void ready(const char *label, SOCKET socket) {
    struct {
        DWORD count;
        SOCKET array[1];
    } read = {1, {socket}}, write = {1, {socket}}, except = {1, {socket}};
    struct {
        int seconds;
        int micros;
    } now = {0, 0};
    int(WINAPI *select_of)(int, void *, void *, void *, const void *) =
        (int(WINAPI *)(int, void *, void *, void *, const void *))GetProcAddress(LoadLibraryA("ws2_32.dll"), "select");
    set_error(MARK);
    int got = select_of(0, &read, &write, &except, &now);
    add_text(label);
    add('=');
    add_number((DWORD)got);
    add_text(" r");
    add_number(read.count);
    add_text(" w");
    add_number(write.count);
    add_text(" e");
    add_number(except.count);
    finish();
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
    connect_to = (int(WINAPI *)(SOCKET, const void *, int))GetProcAddress(ws2, "connect");
    LOAD(sock_name, Name, "getsockname");
    LOAD(send_data, Send, "send");
    LOAD(recv_data, Recv, "recv");
    LOAD(send_to, SendTo, "sendto");
    LOAD(recv_from, RecvFrom, "recvfrom");
    LOAD(control, Control, "ioctlsocket");
    LOAD(option, Option, "getsockopt");
    LOAD(swap, Order, "htons");
    static unsigned char data[512];
    startup(0x0202, data);

    heading("== unbound");
    SOCKET a = datagram(), b = datagram();
    nonblocking(a);
    nonblocking(b);
    named("name", a);
    taken("recvfrom", a, 8, 0, 16, 0);
    CALL("recv", recv_data(a, buffer, 8, 0));
    CALL("send", send_data(a, "x", 1, 0));
    available("available", a);
    ready("select", a);

    heading("== send to");
    Internet here = place(127, 1, 0);
    CALL("bind", bind_to(b, &here, 16));
    ports[1] = named("name b", b);
    taken("empty", b, 8, 0, 16, 0);
    CALL("sendto", sent(a, "abc", 3, 0, 127, 1, ports[1]));
    ports[0] = named("name a after", a);
    Sleep(50);
    ready("select", b);
    available("available", b);
    taken("peek", b, 8, 2, 16, 0);
    taken("taken", b, 8, 0, 16, 0);
    taken("again", b, 8, 0, 16, 0);

    heading("== sizes");
    sent(a, "0123456789", 10, 0, 127, 1, ports[1]);
    sent(a, "XY", 2, 0, 127, 1, ports[1]);
    Sleep(50);
    available("available two", b);
    taken("short", b, 4, 0, 16, 0);
    taken("next", b, 4, 0, 16, 0);
    CALL("zero", sent(a, "", 0, 0, 127, 1, ports[1]));
    Sleep(50);
    ready("select zero", b);
    available("available zero", b);
    taken("zero", b, 8, 0, 16, 0);
    sent(a, "abc", 3, 0, 127, 1, ports[1]);
    Sleep(50);
    taken("no name", b, 8, 0, 0, 1);
    sent(a, "abc", 3, 0, 127, 1, ports[1]);
    Sleep(50);
    taken("small name", b, 8, 0, 8, 0);
    taken("after small name", b, 8, 0, 16, 0);
    CALL("too large", sent(a, buffer, 65508, 0, 127, 1, ports[1]));
    CALL("largest", sent(a, buffer, 65507, 0, 127, 1, ports[1]));
    Sleep(50);
    available("available large", b);
    taken("large short", b, 4, 0, 16, 0);
    taken("large rest", b, 4, 0, 16, 0);

    heading("== arguments");
    Internet to = place(127, 1, ports[1]);
    CALL("null data", send_to(a, NULL, 3, 0, &to, 16));
    CALL("negative", send_to(a, "x", -1, 0, &to, 16));
    CALL("short name", send_to(a, "x", 1, 0, &to, 8));
    CALL("null name", send_to(a, "x", 1, 0, NULL, 0));
    to.family = 0;
    CALL("family", send_to(a, "x", 1, 0, &to, 16));
    to = place(127, 1, 0);
    CALL("port zero", send_to(a, "x", 1, 0, &to, 16));
    to = place(0, 0, ports[1]);
    CALL("address zero", send_to(a, "x", 1, 0, &to, 16));
    to = place(255, 255, 9);
    to.address[1] = 255;
    to.address[2] = 255;
    CALL("broadcast", send_to(a, "x", 1, 0, &to, 16));
    taken("drain", b, 8, 0, 16, 0);
    CALL("recv flags", recv_data(b, buffer, 8, 0x1000));

    heading("== connected");
    SOCKET c = datagram();
    nonblocking(c);
    CALL("connect", connect_to(c, &here, 16));
    to = place(127, 1, ports[1]);
    CALL("connect b", connect_to(c, &to, 16));
    ports[2] = named("name c", c);
    ready("select", c);
    CALL("send", send_data(c, "hi", 2, 0));
    Sleep(50);
    taken("b takes", b, 8, 0, 16, 0);
    sent(b, "yo", 2, 0, 127, 1, ports[2]);
    sent(a, "no", 2, 0, 127, 1, ports[2]);
    Sleep(50);
    CALL("recv", recv_data(c, buffer, 8, 0));
    CALL("recv other", recv_data(c, buffer, 8, 0));
    CALL("sendto connected", sent(c, "st", 2, 0, 127, 1, ports[0]));
    Sleep(50);
    taken("a takes", a, 8, 0, 16, 0);
    to = place(0, 0, 0);
    CALL("disconnect", connect_to(c, &to, 16));
    CALL("send after", send_data(c, "x", 1, 0));
    named("name c after", c);

    heading("== nowhere");
    SOCKET d = datagram();
    nonblocking(d);
    CALL("sendto closed port", sent(d, "x", 1, 0, 127, 1, 9));
    Sleep(100);
    ready("select", d);
    taken("unconnected", d, 8, 0, 16, 0);
    taken("unconnected again", d, 8, 0, 16, 0);
    to = place(127, 1, 9);
    CALL("connect", connect_to(d, &to, 16));
    CALL("send", send_data(d, "x", 1, 0));
    Sleep(100);
    ready("select after", d);
    CALL("recv", recv_data(d, buffer, 8, 0));
    CALL("recv again", recv_data(d, buffer, 8, 0));

    heading("== closed");
    close_socket(b);
    CALL("sendto after close", sent(a, "x", 1, 0, 127, 1, ports[1]));
    Sleep(100);
    taken("after close", a, 8, 0, 16, 0);
    taken("after close again", a, 8, 0, 16, 0);
    taken("after close third", a, 8, 0, 16, 0);
    SOCKET e = datagram();
    CALL("rebind", bind_to(e, &(Internet){2, swap(ports[1]), {127, 0, 0, 1}, {0}}, 16));

    heading("== queue");
    SOCKET f = datagram(), g = datagram();
    nonblocking(f);
    nonblocking(g);
    bind_to(f, &here, 16);
    ports[1] = named("name f", f);
    sent(g, "", 0, 0, 127, 1, ports[1]);
    sent(g, "abc", 3, 0, 127, 1, ports[1]);
    sent(g, "", 0, 0, 127, 1, ports[1]);
    Sleep(50);
    available("mixed", f);
    taken("first", f, 8, 0, 16, 0);
    available("mixed after", f);
    taken("second", f, 8, 0, 16, 0);
    available("one empty", f);
    taken("third", f, 8, 0, 16, 0);
    sent(g, "ok", 2, 0, 127, 1, ports[1]);
    Sleep(50);
    ports[2] = named("name g", g);
    sent(g, "x", 1, 0, 127, 1, 9);
    sent(f, "after", 5, 0, 127, 1, ports[2]);
    Sleep(100);
    available("error then data", g);
    taken("peek error", g, 8, 2, 16, 0);
    taken("error", g, 8, 0, 16, 0);
    taken("data", g, 8, 0, 16, 0);
    for (int at = 0; at < 3; at++) {
        sent(g, "x", 1, 0, 127, 1, 9);
    }
    Sleep(100);
    taken("errors one", g, 8, 0, 16, 0);
    taken("errors two", g, 8, 0, 16, 0);
    taken("errors three", g, 8, 0, 16, 0);
    taken("errors four", g, 8, 0, 16, 0);
    for (int size = 1000; size <= 40000; size *= 40) {
        for (int at = 0; at < 200; at++) {
            sent(g, buffer, size, 0, 127, 1, ports[1]);
        }
        Sleep(200);
        available("full", f);
        int count = 0;
        while (recv_data(f, buffer, 65535, 0) >= 0) {
            count++;
        }
        add_text("kept=");
        add_number((DWORD)count);
        finish();
    }
    ExitProcess(42);
}
