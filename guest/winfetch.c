/*
 * 機械の外の相手と TCP と UDP で話す (ws2_32)。引数は相手の名前か番地と、TCP の port と UDP の port。
 * TCP は一行を送り、送りを閉じ、相手が閉じるまで受ける。UDP は一つ送り、返事を一つ受ける。
 */
#include "row.h"

typedef DWORD SOCKET;
typedef void *HMODULE;
typedef unsigned short WORD;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);
IMPORT const char *WINAPI GetCommandLineA(void);

typedef struct {
    WORD family;
    WORD port;
    DWORD address;
    unsigned char zero[8];
} Internet;

typedef int(WINAPI *Startup)(WORD version, void *data);
typedef int(WINAPI *Error)(void);
typedef SOCKET(WINAPI *Make)(int family, int kind, int protocol);
typedef int(WINAPI *Connect)(SOCKET socket, const void *address, int length);
typedef int(WINAPI *Send)(SOCKET socket, const void *data, int length, int flags);
typedef int(WINAPI *Receive)(SOCKET socket, void *data, int length, int flags);
typedef int(WINAPI *SendTo)(SOCKET socket, const void *data, int length, int flags, const void *to, int size);
typedef int(WINAPI *ReceiveFrom)(SOCKET socket, void *data, int length, int flags, void *from, int *size);
typedef int(WINAPI *Shut)(SOCKET socket, int how);
typedef WORD(WINAPI *Order)(WORD value);

typedef struct Info {
    int flags;
    int family;
    int socktype;
    int protocol;
    DWORD length;
    char *name;
    Internet *address;
    struct Info *next;
} Info;

typedef int(WINAPI *Lookup)(const char *node, const char *service, const Info *hints, Info **found);
typedef void(WINAPI *Release)(Info *found);

/* 次の引数を `out` に写し、読み終えた位置を返す。 */
static const char *word(const char *at, char *out) {
    while (*at != 0 && *at != ' ') {
        at++;
    }
    while (*at == ' ') {
        at++;
    }
    int count = 0;
    while (at[count] != 0 && at[count] != ' ' && count < 63) {
        out[count] = at[count];
        count++;
    }
    out[count] = 0;
    return at;
}

static WORD number(const char *text) {
    DWORD value = 0;
    while (*text >= '0' && *text <= '9') {
        value = value * 10 + (DWORD)(*text++ - '0');
    }
    return (WORD)value;
}

static void result(const char *label, int value, Error last_error) {
    add_text(label);
    add('=');
    add_number((DWORD)value);
    if (value < 0) {
        add('!');
        add_number((DWORD)last_error());
    }
    finish();
}

static void text(const char *label, char *data, int length) {
    add_text(label);
    add(' ');
    for (int at = 0; at < length; at++) {
        add(data[at]);
    }
    finish();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HMODULE ws2 = LoadLibraryA("ws2_32.dll");
#define LOAD(type, name, symbol) type name = (type)GetProcAddress(ws2, symbol)
    LOAD(Startup, startup, "WSAStartup");
    LOAD(Error, last_error, "WSAGetLastError");
    LOAD(Make, make, "socket");
    LOAD(Connect, connect_to, "connect");
    LOAD(Send, send_to_peer, "send");
    LOAD(Receive, receive, "recv");
    LOAD(SendTo, send_datagram, "sendto");
    LOAD(ReceiveFrom, receive_datagram, "recvfrom");
    LOAD(Shut, shut, "shutdown");
    LOAD(Order, swap, "htons");
    LOAD(Lookup, lookup, "getaddrinfo");
    LOAD(Release, release, "freeaddrinfo");
    static unsigned char data[512];
    startup(0x0202, data);
    static char host[64], tcp_port[64], udp_port[64];
    const char *at = word(GetCommandLineA(), host);
    at = word(at, tcp_port);
    word(at, udp_port);

    static char reply[256];
    Internet to = {2, 0, 0, {0}};
    static const Info wanted = {0, 2, 1, 6, 0, 0, 0, 0};
    Info *found = 0;
    result("getaddrinfo", lookup(host, 0, &wanted, &found), last_error);
    if (found == 0) {
        ExitProcess(1);
    }
    to.address = found->address->address;
    release(found);
    to.port = swap(number(tcp_port));
    SOCKET stream = make(2, 1, 0);
    result("connect", connect_to(stream, &to, 16), last_error);
    result("send", send_to_peer(stream, "ping\n", 5, 0), last_error);
    result("shutdown", shut(stream, 1), last_error);
    int total = 0, got;
    while (total < (int)sizeof(reply) && (got = receive(stream, reply + total, (int)sizeof(reply) - total, 0)) > 0) {
        total += got;
    }
    text("stream", reply, total);

    to.port = swap(number(udp_port));
    SOCKET datagram = make(2, 2, 0);
    result("sendto", send_datagram(datagram, "question", 8, 0, &to, 16), last_error);
    Internet from;
    int length = 16;
    got = receive_datagram(datagram, reply, (int)sizeof(reply), 0, &from, &length);
    result("recvfrom", got, last_error);
    text("datagram", reply, got > 0 ? got : 0);
    ExitProcess(0);
}
