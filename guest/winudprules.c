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

IMPORT void WINAPI ExitProcess(DWORD code);
IMPORT void *WINAPI CreateThread(void *security, DWORD stack, DWORD(WINAPI *start)(void *), void *argument, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(void *handle, DWORD ms);
typedef void *HANDLE;
static SOCKET parked;
static DWORD WINAPI closer(void *unused) {
    (void)unused;
    Sleep(100);
    close_socket(parked);
    return 0;
}
static DWORD WINAPI sender(void *unused) {
    (void)unused;
    Sleep(100);
    sent(datagram(), "wake", 4, 0, 127, 1, ports[0]);
    return 0;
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
    Shutdown shut = (Shutdown)GetProcAddress(ws2, "shutdown");
    Name peer_name = (Name)GetProcAddress(ws2, "getpeername");
    LOAD(swap, Order, "htons");
    static unsigned char data[512];
    startup(0x0202, data);

    Internet here = place(127, 1, 0);

    heading("== capacity");
    static const int sizes[] = {0, 100, 1000, 1024, 40000, 65507};
    for (int which = 0; which < 6; which++) {
        SOCKET f = datagram(), g = datagram();
        nonblocking(f);
        bind_to(f, &here, 16);
        ports[1] = named("name f", f);
        int size = sizes[which];
        int total = size < 8 ? 2000 : 400000 / size + 40;
        for (int at = 0; at < total; at++) {
            sent(g, buffer, size, 0, 127, 1, ports[1]);
        }
        Sleep(200);
        add_text("size=");
        add_number((DWORD)size);
        add_text(" sent=");
        add_number((DWORD)total);
        finish();
        available("full", f);
        int count = 0;
        while (recv_data(f, buffer, 65535, 0) >= 0) {
            count++;
        }
        add_text("kept=");
        add_number((DWORD)count);
        finish();
        close_socket(f);
        close_socket(g);
    }

    heading("== refill");
    {
        SOCKET f = datagram(), g = datagram();
        nonblocking(f);
        bind_to(f, &here, 16);
        ports[1] = named("name f", f);
        for (int at = 0; at < 200; at++) {
            sent(g, buffer, 1000, 0, 127, 1, ports[1]);
        }
        Sleep(100);
        recv_data(f, buffer, 65535, 0);
        for (int at = 0; at < 20; at++) {
            sent(g, buffer, 1000, 0, 127, 1, ports[1]);
        }
        Sleep(100);
        int count = 0;
        while (recv_data(f, buffer, 65535, 0) >= 0) {
            count++;
        }
        add_text("after one read and twenty more=");
        add_number((DWORD)count);
        finish();
        for (int at = 0; at < 100; at++) {
            sent(g, buffer, 1000, 0, 127, 1, ports[1]);
        }
        sent(g, buffer, 40000, 0, 127, 1, ports[1]);
        sent(g, buffer, 10, 0, 127, 1, ports[1]);
        Sleep(100);
        count = 0;
        int last = 0, got;
        while ((got = recv_data(f, buffer, 65535, 0)) >= 0) {
            count++;
            last = got;
        }
        add_text("crossing=");
        add_number((DWORD)count);
        add_text(" last=");
        add_number((DWORD)last);
        finish();
    }

    heading("== full then empty");
    {
        SOCKET f = datagram(), g = datagram();
        nonblocking(f);
        bind_to(f, &here, 16);
        ports[1] = named("name f", f);
        for (int at = 0; at < 200; at++) {
            sent(g, buffer, 1000, 0, 127, 1, ports[1]);
        }
        for (int at = 0; at < 5; at++) {
            sent(g, "", 0, 0, 127, 1, ports[1]);
        }
        Sleep(200);
        int empty = 0, full = 0, got;
        while ((got = recv_data(f, buffer, 65535, 0)) >= 0) {
            if (got == 0) {
                empty++;
            } else {
                full++;
            }
        }
        add_text("zeros=");
        add_number((DWORD)empty);
        add_text(" full=");
        add_number((DWORD)full);
        finish();
    }

    heading("== errors only");
    {
        SOCKET d = datagram();
        nonblocking(d);
        sent(d, "x", 1, 0, 127, 1, 9);
        Sleep(100);
        available("error only", d);
        CALL("recv small", recv_data(d, buffer, 0, 0));
        sent(d, "x", 1, 0, 127, 1, 9);
        Sleep(100);
        ports[0] = named("name d", d);
        taken("error no name", d, 8, 0, 0, 1);
        sent(d, "x", 1, 0, 127, 1, 9);
        Sleep(100);
        taken("error small name", d, 8, 0, 8, 0);
        taken("after", d, 8, 0, 16, 0);
        for (int at = 0; at < 20; at++) {
            sent(d, "x", 1, 0, 127, 1, 9);
        }
        Sleep(200);
        int count = 0;
        while (recv_data(d, buffer, 8, 0) == -1 && last_error() == 10054) {
            count++;
        }
        add_text("errors kept=");
        add_number((DWORD)count);
        finish();
    }

    heading("== charges");
    for (int round = 0; round < 1; round++) {
        SOCKET f = datagram(), g = datagram();
        nonblocking(f);
        nonblocking(g);
        bind_to(f, &here, 16);
        bind_to(g, &here, 16);
        ports[1] = named("name f", f);
        int errors = 20;
        int zeros = 500;
        for (int at = 0; at < errors; at++) {
            sent(f, "x", 1, 0, 127, 1, 9);
        }
        for (int at = 0; at < zeros; at++) {
            sent(g, "", 0, 0, 127, 1, ports[1]);
        }
        Sleep(200);
        for (int at = 0; at < 200; at++) {
            sent(g, buffer, 1000, 0, 127, 1, ports[1]);
        }
        Sleep(200);
        int failed = 0, empty = 0, full = 0;
        for (;;) {
            int got = recv_data(f, buffer, 65535, 0);
            if (got == 1000) {
                full++;
            } else if (got == 0) {
                empty++;
            } else if (got < 0 && last_error() == 10054) {
                failed++;
            } else {
                break;
            }
        }
        add_text("errors=");
        add_number((DWORD)failed);
        add_text(" zeros=");
        add_number((DWORD)empty);
        add_text(" full=");
        add_number((DWORD)full);
        finish();
        close_socket(f);
        close_socket(g);
    }

    heading("== connected");
    {
        SOCKET a = datagram(), b = datagram(), c = datagram();
        nonblocking(a);
        nonblocking(b);
        nonblocking(c);
        bind_to(a, &here, 16);
        bind_to(b, &here, 16);
        bind_to(c, &here, 16);
        ports[0] = named("name a", a);
        ports[1] = named("name b", b);
        ports[2] = named("name c", c);
        Internet name;
        int length = 16;
        CALL("peer unconnected", peer_name(c, &name, &length));
        sent(a, "early", 5, 0, 127, 1, ports[2]);
        Sleep(50);
        Internet to = place(127, 1, ports[1]);
        CALL("connect", connect_to(c, &to, 16));
        named("name c connected", c);
        length = 16;
        CALL("peer", peer_name(c, &name, &length));
        add_text("peer port is b=");
        add_number(swap(name.port) == ports[1]);
        finish();
        taken("early data", c, 8, 0, 16, 0);
        sent(a, "no", 2, 0, 127, 1, ports[2]);
        Sleep(50);
        taken("other sender", a, 8, 0, 16, 0);
        sent(b, "0123456789", 10, 0, 127, 1, ports[2]);
        Sleep(50);
        CALL("recv short", recv_data(c, buffer, 4, 0));
        CALL("recv after short", recv_data(c, buffer, 8, 0));
        sent(b, "", 0, 0, 127, 1, ports[2]);
        sent(b, "zz", 2, 0, 127, 1, ports[2]);
        Sleep(50);
        CALL("recv null", recv_data(c, NULL, 0, 0));
        CALL("recv into nothing", recv_data(c, buffer, 0, 0));
        CALL("recv null some", recv_data(c, NULL, 4, 0));
        CALL("send empty", send_data(c, NULL, 0, 0));
        CALL("send flags", send_data(c, "x", 1, 0x1000));
        CALL("send dontroute", send_data(c, "x", 1, 4));
        CALL("shutdown receive", shut(c, 0));
        CALL("recv after shutdown", recv_data(c, buffer, 8, 0));
        CALL("shutdown send", shut(c, 1));
        CALL("send after shutdown", send_data(c, "x", 1, 0));
        CALL("sendto after shutdown", sent(c, "x", 1, 0, 127, 1, ports[0]));
        SOCKET d = datagram();
        CALL("shutdown unconnected", shut(d, 1));
        CALL("sendto after unconnected shutdown", sent(d, "x", 1, 0, 127, 1, ports[0]));
        CALL("connect family", connect_to(d, &(Internet){0, 0, {127, 0, 0, 1}, {0}}, 16));
        CALL("connect short", connect_to(d, &to, 8));
    }

    heading("== sources");
    {
        SOCKET any = datagram(), exact = datagram(), two = datagram(), g = datagram();
        nonblocking(any);
        nonblocking(exact);
        nonblocking(two);
        nonblocking(g);
        bind_to(any, &(Internet){2, 0, {0, 0, 0, 0}, {0}}, 16);
        ports[0] = named("name any", any);
        CALL("exact same port", bind_to(exact, &(Internet){2, swap(ports[0]), {127, 0, 0, 1}, {0}}, 16));
        CALL("sendto one", sent(g, "one", 3, 0, 127, 1, ports[0]));
        CALL("sendto two", sent(g, "two", 3, 0, 127, 2, ports[0]));
        ports[1] = named("name g", g);
        Sleep(50);
        taken("exact", exact, 8, 0, 16, 0);
        taken("exact more", exact, 8, 0, 16, 0);
        taken("any", any, 8, 0, 16, 0);
        taken("any more", any, 8, 0, 16, 0);
        bind_to(two, &(Internet){2, 0, {127, 0, 0, 2}, {0}}, 16);
        ports[2] = named("name two", two);
        sent(any, "from any", 8, 0, 127, 2, ports[2]);
        sent(two, "back", 4, 0, 127, 1, ports[0]);
        sent(two, "to one of two", 4, 0, 127, 1, ports[2]);
        Sleep(50);
        taken("two takes", two, 8, 0, 16, 0);
        taken("exact takes", exact, 8, 0, 16, 0);
        taken("two error", two, 8, 0, 16, 0);
    }

    heading("== connected more");
    {
        SOCKET a = datagram(), b = datagram(), c = datagram();
        nonblocking(a);
        nonblocking(b);
        nonblocking(c);
        bind_to(a, &here, 16);
        bind_to(b, &here, 16);
        ports[0] = named("name a", a);
        ports[1] = named("name b", b);
        bind_to(c, &(Internet){2, 0, {0, 0, 0, 0}, {0}}, 16);
        ports[2] = named("name c", c);
        CALL("connect any port", connect_to(c, &(Internet){2, swap(ports[1]), {0, 0, 0, 0}, {0}}, 16));
        named("name c after that", c);
        Internet to = place(127, 1, ports[1]);
        CALL("connect", connect_to(c, &to, 16));
        named("name c connected", c);
        CALL("null name", send_to(c, "to peer", 7, 0, NULL, 0));
        Sleep(50);
        taken("b takes", b, 8, 0, 16, 0);
        sent(b, "0123456789", 10, 0, 127, 1, ports[2]);
        Sleep(50);
        CALL("recv peek short", recv_data(c, buffer, 4, 2));
        CALL("recv waitall", recv_data(c, buffer, 8, 8));
        CALL("recv oob", recv_data(c, buffer, 8, 1));
        CALL("send oob", send_data(c, "x", 1, 1));
        available("still", c);
        taken("recvfrom connected", c, 16, 0, 16, 0);
        CALL("disconnect", connect_to(c, &(Internet){2, 0, {0, 0, 0, 0}, {0}}, 16));
        Internet name;
        int length = 16;
        CALL("peer after", peer_name(c, &name, &length));
        sent(a, "a", 1, 0, 127, 1, ports[2]);
        Sleep(50);
        taken("after disconnect", c, 8, 0, 16, 0);
        SOCKET u = datagram();
        CALL("disconnect unbound", connect_to(u, &(Internet){2, 0, {0, 0, 0, 0}, {0}}, 16));
        named("name u", u);
    }

    heading("== shut");
    {
        SOCKET a = datagram(), b = datagram();
        nonblocking(a);
        nonblocking(b);
        bind_to(a, &here, 16);
        bind_to(b, &here, 16);
        ports[0] = named("name a", a);
        ports[1] = named("name b", b);
        sent(b, "held", 4, 0, 127, 1, ports[0]);
        Sleep(50);
        CALL("shutdown receive", shut(a, 0));
        ready("select", a);
        available("available", a);
        taken("recvfrom", a, 8, 0, 16, 0);
        sent(b, "more", 4, 0, 127, 1, ports[0]);
        Sleep(50);
        available("available more", a);
        CALL("sendto", sent(a, "x", 1, 0, 127, 1, ports[1]));
        CALL("shutdown send", shut(b, 1));
        ready("select b", b);
        taken("b takes", b, 8, 0, 16, 0);
        CALL("shutdown bad", shut(b, 3));
        CALL("shutdown both", shut(b, 2));
        ready("select both", b);
    }
    heading("== except");
    {
        SOCKET a = datagram(), b = datagram(), c = datagram(), d = datagram();
        nonblocking(a);
        nonblocking(b);
        bind_to(a, &here, 16);
        bind_to(b, &here, 16);
        bind_to(c, &here, 16);
        ready("plain", a);
        CALL("shutdown receive", shut(a, 0));
        ready("after shutdown receive", a);
        CALL("shutdown send", shut(c, 1));
        ready("after shutdown send", c);
        CALL("failed connect", connect_to(b, &(Internet){2, swap(5), {0, 0, 0, 0}, {0}}, 16));
        ready("after failed connect", b);
        ready("again", b);
        CALL("good connect", connect_to(b, &(Internet){2, swap(5), {127, 0, 0, 1}, {0}}, 16));
        ready("after good connect", b);
        CALL("family", connect_to(d, &(Internet){0, swap(5), {127, 0, 0, 1}, {0}}, 16));
        int length = 16;
        Internet mine;
        CALL("name d", sock_name(d, &mine, &length));
    }

    heading("== more");
    {
        SOCKET a = datagram(), b = datagram();
        nonblocking(a);
        nonblocking(b);
        bind_to(a, &here, 16);
        bind_to(b, &here, 16);
        ports[0] = named("name a", a);
        ports[1] = named("name b", b);
        CALL("disconnect never connected", connect_to(a, &(Internet){2, 0, {0, 0, 0, 0}, {0}}, 16));
        CALL("connect any zero port", connect_to(a, &(Internet){2, swap(5), {0, 0, 0, 0}, {0}}, 16));
        CALL("shutdown receive", shut(a, 0));
        ready("select", a);
        sent(b, "late", 4, 0, 127, 1, ports[0]);
        Sleep(50);
        ready("select with data", a);
        SOCKET c = datagram();
        nonblocking(c);
        sent(c, "x", 1, 0, 127, 1, 9);
        Sleep(100);
        int value = 99, length = 4;
        CALL("so_error", option(c, 0xFFFF, 0x1007, &value, &length));
        add_text("value=");
        add_number((DWORD)value);
        finish();
        available("still", c);
        taken("error", c, 8, 0, 16, 0);
        SOCKET d = datagram(), e = datagram();
        nonblocking(d);
        bind_to(d, &here, 16);
        ports[2] = named("name d", d);
        CALL("sendto self", sent(d, "me", 2, 0, 127, 1, ports[2]));
        Sleep(50);
        taken("self", d, 8, 0, 16, 0);
        sent(e, "x", 1, 0, 127, 1, ports[2]);
        ports[3] = named("name e", e);
        close_socket(e);
        Sleep(50);
        taken("from a closed one", d, 8, 0, 16, 0);
        CALL("sendto back", sent(d, "x", 1, 0, 127, 1, ports[3]));
        Sleep(100);
        taken("back", d, 8, 0, 16, 0);
        CALL("connect", connect_to(d, &(Internet){2, swap(9), {127, 0, 0, 1}, {0}}, 16));
        CALL("sendto elsewhere", sent(d, "x", 1, 0, 127, 1, 9));
        Sleep(100);
        CALL("disconnect", connect_to(d, &(Internet){2, 0, {0, 0, 0, 0}, {0}}, 16));
        available("kept error", d);
        taken("kept", d, 8, 0, 16, 0);
        named("name d after", d);
    }

    heading("== stream");
    {
        int(WINAPI *listen_on)(SOCKET, int) = (int(WINAPI *)(SOCKET, int))GetProcAddress(ws2, "listen");
        SOCKET(WINAPI *accept_from)(SOCKET, void *, int *) = (SOCKET(WINAPI *)(SOCKET, void *, int *))GetProcAddress(ws2, "accept");
        here = place(127, 1, 0);
        SOCKET l = make(2, 1, 0), c = make(2, 1, 0);
        SOCKET lone = make(2, 1, 0);
        CALL("sendto unconnected", sent(lone, "x", 1, 0, 127, 1, 9));
        CALL("recvfrom unconnected", recv_from(lone, buffer, 8, 0, NULL, NULL));
        bind_to(l, &here, 16);
        listen_on(l, 4);
        ports[1] = named("name l", l);
        Internet to = place(127, 1, ports[1]);
        connect_to(c, &to, 16);
        SOCKET s = accept_from(l, NULL, NULL);
        ports[0] = named("name c", c);
        CALL("sendto other", sent(c, "ab", 2, 0, 127, 1, 9));
        CALL("sendto null", send_to(c, "cd", 2, 0, NULL, 0));
        CALL("sendto short name", send_to(c, "ef", 2, 0, &to, 8));
        Sleep(50);
        taken("recvfrom", s, 8, 0, 16, 0);
        sent(c, "gh", 2, 0, 127, 1, 9);
        Sleep(50);
        taken("recvfrom small name", s, 8, 0, 4, 0);
    }
    heading("== connected shutdown");
    {
        SOCKET d = datagram();
        nonblocking(d);
        CALL("shutdown unbound", shut(d, 0));
        CALL("recv after it", recv_data(d, buffer, 8, 0));
        CALL("bind after it", bind_to(d, &(Internet){2, 0, {127, 0, 0, 1}, {0}}, 16));
        CALL("recv after bind", recv_data(d, buffer, 8, 0));
        SOCKET a = datagram(), b = datagram(), x = datagram();
        nonblocking(a);
        nonblocking(b);
        here = place(127, 1, 0);
        bind_to(a, &here, 16);
        ports[2] = named("name a", a);
        CALL("bind same port any", bind_to(b, &(Internet){2, swap(ports[2]), {0, 0, 0, 0}, {0}}, 16));
        Internet to = place(127, 1, 9);
        connect_to(a, &to, 16);
        CALL("to the connected one", sent(x, "y", 1, 0, 127, 1, ports[2]));
        Sleep(50);
        taken("connected", a, 8, 0, 16, 0);
        taken("any", b, 8, 0, 16, 0);
        CALL("recvfrom negative", recv_from(a, buffer, -1, 0, NULL, NULL));
        CALL("recv negative", recv_data(a, buffer, -1, 0));
        CALL("recvfrom flags", recv_from(a, buffer, 8, 0x1000, NULL, NULL));
        CALL("sendto flags", send_to(x, "x", 1, 0x1000, &to, 16));
    }
    heading("== blocked");
    {
        SOCKET f = datagram();
        bind_to(f, &here, 16);
        ports[0] = named("name f", f);
        parked = f;
        HANDLE worker = CreateThread(NULL, 0, sender, NULL, 0, NULL);
        taken("woken by a datagram", f, 8, 0, 16, 0);
        WaitForSingleObject(worker, 0xFFFFFFFF);
        worker = CreateThread(NULL, 0, closer, NULL, 0, NULL);
        CALL("closed while waiting", recv_from(f, buffer, 8, 0, NULL, NULL));
        WaitForSingleObject(worker, 0xFFFFFFFF);
    }
    ExitProcess(42);
}
