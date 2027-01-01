/*
 * select の答えを測る (ws2_32 の select・__WSAFDIsSet)。外とは話さない。
 *
 * 各呼び出しを `名前=返り値` と、呼ぶ前に 1234 を置いた最後のエラーが変われば `!エラー` で書き、続けて残った集合を
 * 名前の番号で書く。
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
static __attribute__((unused)) void paired(const char *label, SOCKET first, SOCKET second) {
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

static __attribute__((unused)) void accepted(const char *label, SOCKET listener, SOCKET *out_socket, int room, int no_name, int no_length) {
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

static __attribute__((unused)) void got(const char *label, SOCKET socket, int length, int flags) {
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

static __attribute__((unused)) void available(const char *label, SOCKET socket) {
    DWORD count = 0xCCCCCCCCu;
    CALL(label, control(socket, 0x4004667F, &count));
    report("  available", (int)count, (int)MARK);
}

static __attribute__((unused)) void pending(const char *label, SOCKET socket) {
    DWORD value = 0xCCCCCCCCu;
    int length = 4;
    CALL(label, option(socket, 0xFFFF, 0x1007, &value, &length));
    report("  so_error", (int)value, (int)MARK);
}


typedef struct {
    DWORD count;
    SOCKET array[64];
} Set;

typedef struct {
    int seconds;
    int micros;
} Time;

typedef int(WINAPI *Select)(int count, Set *read, Set *write, Set *except, const Time *timeout);
typedef int(WINAPI *IsSet)(SOCKET socket, Set *set);
static Select select_of;
static IsSet is_set;

static SOCKET known[8];

static void set_of(Set *set, const char *members) {
    set->count = 0;
    for (; *members != 0; members++) {
        set->array[set->count++] = known[*members - '0'];
    }
}

static void shown(const Set *set, const char *members) {
    add(' ');
    add('[');
    if (members == NULL) {
        add('-');
    } else {
        for (DWORD at = 0; at < set->count; at++) {
            for (int name = 0; name < 8; name++) {
                if (known[name] == set->array[at]) {
                    add((char)('0' + name));
                    break;
                }
            }
        }
    }
    add(']');
}

static void ask(const char *label, const char *r, const char *w, const char *e, int ms) {
    static Set read, write, except;
    Time time = {ms / 1000, ms % 1000 * 1000};
    if (r) {
        set_of(&read, r);
    }
    if (w) {
        set_of(&write, w);
    }
    if (e) {
        set_of(&except, e);
    }
    set_error(MARK);
    DWORD before = GetTickCount();
    int got = select_of(0, r ? &read : NULL, w ? &write : NULL, e ? &except : NULL, ms == -1 ? NULL : &time);
    int error = last_error();
    DWORD spent = GetTickCount() - before;
    add_text(label);
    add('=');
    add_number((DWORD)got);
    if (error != (int)MARK) {
        add('!');
        add_number((DWORD)error);
    }
    shown(&read, r);
    shown(&write, w);
    shown(&except, e);
    if (spent >= 90) {
        add_text(" waited");
    }
    finish();
}


static SOCKET other;

static DWORD WINAPI later_send(void *argument) {
    Sleep(200);
    send_to(other, "late", 4, 0);
    return (DWORD)(__UINTPTR_TYPE__)argument;
}

static DWORD WINAPI later_close(void *argument) {
    Sleep(200);
    close_socket(other);
    return (DWORD)(__UINTPTR_TYPE__)argument;
}

static void threaded(DWORD(WINAPI *body)(void *)) {
    DWORD id;
    CreateThread(NULL, 0, body, NULL, 0, &id);
}

static const WORD port = 47400;

static void pair(SOCKET listener, SOCKET *client, SOCKET *peer) {
    *client = stream();
    connected(*client, 127, 1, port);
    *peer = accept_from(listener, NULL, NULL);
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
    recv_from = (Recv)GetProcAddress(ws2, "recv");
    LOAD(shut, Shutdown, "shutdown");
    LOAD(control, Control, "ioctlsocket");
    LOAD(option, Option, "getsockopt");
    LOAD(swap, Order, "htons");

    LOAD(select_of, Select, "select");
    is_set = (IsSet)GetProcAddress(ws2, "__WSAFDIsSet");
    static unsigned char data[512];
    startup(0x0202, data);
    SOCKET listener = server(port, 127, 1, 5);
    SOCKET client, peer;
    known[0] = listener;

    heading("== arguments");
    /* 混んだ Windows では、初めの select が待たないのに 100ms かかることがある。測る前に一度呼んでおく。 */
    static const Time zero = {0, 0};
    select_of(0, NULL, NULL, NULL, &zero);
    ask("nothing", NULL, NULL, NULL, 0);
    ask("nothing wait", NULL, NULL, NULL, 100);
    ask("empty", "", NULL, NULL, 0);
    ask("empty three", "", "", "", 100);
    known[7] = 0x12345678;
    ask("not socket", "07", NULL, NULL, 0);
    ask("not socket second", NULL, "7", "0", 0);
    static Set negative;
    set_of(&negative, "0");
    Time bad = {-1, 0};
    CALL("negative seconds", select_of(0, &negative, NULL, NULL, &bad));
    Time wide = {0, 2000000};
    set_of(&negative, "0");
    CALL("large micros", select_of(0, &negative, NULL, NULL, &wide));
    DWORD before = GetTickCount();
    select_of(0, &negative, NULL, NULL, &bad);
    add_text(GetTickCount() - before >= 90 ? "negative waited" : "negative at once");
    finish();
    set_of(&negative, "0");
    before = GetTickCount();
    select_of(0, &negative, NULL, NULL, &wide);
    DWORD spent = GetTickCount() - before;
    add_text(spent >= 1900 ? "large waited 2s" : spent >= 90 ? "large waited" : "large at once");
    finish();

    heading("== listener");
    ask("idle", "0", "0", "0", 0);
    ask("idle wait", "0", NULL, NULL, 100);
    client = stream();
    known[1] = client;
    ask("unconnected", "1", "1", "1", 0);
    connected(client, 127, 1, port);
    ask("pending", "0", "0", "0", 0);
    ask("client", "1", "1", "1", 0);
    peer = accept_from(listener, NULL, NULL);
    known[2] = peer;

    heading("== connected");
    ask("idle", "12", "12", "12", 0);
    ask("idle wait", "12", NULL, NULL, 100);
    send_to(client, "ab", 2, 0);
    Sleep(50);
    ask("data", "102", "21", NULL, 0);
    ask("twice", "22", NULL, NULL, 0);
    ask("data wait", "12", NULL, NULL, -1);
    set_of(&negative, "12");
    add_text("isset=");
    add_number((DWORD)is_set(peer, &negative));
    add_number((DWORD)is_set(listener, &negative));
    finish();

    heading("== order");
    ask("write backward alone", NULL, "21", NULL, 0);
    ask("write backward with empty", "", "21", "", 0);
    ask("write twice", NULL, "1121", NULL, 0);
    ask("read then write", "2", "12", NULL, 0);
    ask("except then write", NULL, "12", "2", 0);
    send_to(peer, "c", 1, 0);
    Sleep(50);
    ask("read backward", "21", NULL, NULL, 0);
    ask("read backward write", "21", "12", NULL, 0);
    ask("three reversed", "210", "012", NULL, 0);
    static const char *const ordered[] = {"", "0", "1", "2", "01", "10", "02", "20", "12", "21", "012", "021", "102", "120", "201", "210"};
    for (int r = 1; r < 16; r++) {
        for (int w = 1; w < 16; w++) {
            ask(ordered[r], ordered[r], ordered[w], NULL, 0);
        }
    }

    heading("== closing");
    shut(client, 1);
    Sleep(50);
    ask("peer after shutdown", "2", "2", "2", 0);
    ask("self after shutdown", "1", "1", "1", 0);
    shut(client, 0);
    ask("self after receive shutdown", "1", "1", "1", 0);
    close_socket(client);
    close_socket(peer);
    pair(listener, &client, &peer);
    known[1] = client;
    known[2] = peer;
    close_socket(client);
    Sleep(50);
    ask("closed peer", "2", "2", "2", 0);
    send_to(peer, "x", 1, 0);
    Sleep(50);
    ask("reset", "2", "2", "2", 0);
    close_socket(peer);
    ask("closed handle", "2", NULL, NULL, 0);

    heading("== connect without waiting");
    client = stream();
    known[1] = client;
    nonblocking(client);
    connected(client, 127, 1, port);
    ask("succeeded", "1", "1", "1", 1000);
    close_socket(client);
    peer = accept_from(listener, NULL, NULL);
    close_socket(peer);
    client = stream();
    known[1] = client;
    nonblocking(client);
    connected(client, 127, 1, port + 7);
    ask("refusing", "1", "1", "1", 0);
    ask("refused", "1", "1", "1", 5000);
    ask("refused again", "1", "1", "1", 0);
    SOCKET second = stream(), third = stream();
    known[4] = second;
    known[5] = third;
    nonblocking(second);
    nonblocking(third);
    connected(second, 127, 1, port + 7);
    connected(third, 127, 1, port + 7);
    ask("all refused", NULL, NULL, "145", 5000);
    Sleep(3000);
    static const char *const refused[] = {"1", "4", "5", "14", "41", "145", "154", "415", "451", "514", "541"};
    for (int w = 0; w < 11; w++) {
        for (int e = 0; e < 11; e++) {
            ask(refused[w], "4", refused[w], refused[e], 0);
        }
    }
    close_socket(second);
    close_socket(third);
    connected(client, 127, 1, port + 7);
    ask("retrying", "1", "1", "1", 0);
    close_socket(client);

    heading("== datagram");
    SOCKET udp = make(2, 2, 0);
    known[3] = udp;
    ask("unbound", "3", "3", "3", 0);
    Internet any_udp = place(127, 1, 0);
    bind_to(udp, &any_udp, 16);
    ask("bound", "3", "3", "3", 0);
    close_socket(udp);

    heading("== blocking");
    pair(listener, &client, &peer);
    known[1] = client;
    known[2] = peer;
    other = client;
    threaded(later_send);
    ask("woken by data", "2", NULL, NULL, -1);
    char one[8];
    recv_from(peer, one, 8, 0);
    threaded(later_send);
    ask("woken before timeout", "2", NULL, NULL, 5000);
    recv_from(peer, one, 8, 0);
    other = peer;
    threaded(later_close);
    ask("own closed", "2", NULL, NULL, 1000);
    close_socket(client);
    ExitProcess(42);
}
