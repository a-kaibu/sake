/*
 * 127.0.0.0/8 の外と、待ち受けていない 127.0.0.2 への connect の答えを測る (ws2_32)。外へは届かない番地だけを問う。
 */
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

typedef struct {
    DWORD count;
    SOCKET array[1];
} Set;

typedef struct {
    int seconds;
    int micros;
} Time;

typedef int(WINAPI *Startup)(WORD version, void *data);
typedef int(WINAPI *Error)(void);
typedef void(WINAPI *SetError)(int error);
typedef SOCKET(WINAPI *Make)(int family, int kind, int protocol);
typedef int(WINAPI *Close)(SOCKET socket);
typedef int(WINAPI *Connect)(SOCKET socket, const void *address, int length);
typedef int(WINAPI *Name)(SOCKET socket, void *address, int *length);
typedef int(WINAPI *Control)(SOCKET socket, long command, DWORD *argument);
typedef int(WINAPI *Option)(SOCKET socket, int level, int name, void *value, int *length);
typedef WORD(WINAPI *Order)(WORD value);
typedef int(WINAPI *Select)(int count, Set *read, Set *write, Set *except, const Time *timeout);

static Error last_error;
static SetError set_error;
static Make make;
static Close close_socket;
static Connect connect_to;
static Name sock_name;
static Control control;
static Option option;
static Order swap;
static Select select_of;

static void answered(const char *label, int value) {
    int error = last_error();
    add_text(label);
    add('=');
    add_number((DWORD)value);
    if (error != (int)MARK) {
        add('!');
        add_number((DWORD)error);
    }
}

static void named(SOCKET socket) {
    Internet mine;
    int length = 16;
    set_error(MARK);
    answered(" name", sock_name(socket, &mine, &length));
    add(' ');
    add_number(mine.address[0]);
    add_text(mine.port == 0 ? " zero" : " port");
}

static void tried(const char *label, unsigned char first, unsigned char second, unsigned char third, unsigned char fourth) {
    Internet to = {2, 0, {first, second, third, fourth}, {0}};
    to.port = swap(9);
    for (int waiting = 1; waiting >= 0; waiting--) {
        SOCKET socket = make(2, 1, 0);
        if (!waiting) {
            DWORD on = 1;
            control(socket, (long)0x8004667E, &on);
        }
        add_text(label);
        set_error(MARK);
        answered(waiting ? " connect" : " nonblocking", connect_to(socket, &to, 16));
        named(socket);
        if (!waiting) {
            static Set except;
            except.count = 1;
            except.array[0] = socket;
            Time patience = {5, 0};
            set_error(MARK);
            answered(" except", select_of(0, NULL, NULL, &except, &patience));
            int value = 0, size = 4;
            option(socket, 0xFFFF, 0x1007, &value, &size);
            add_text(" SO_ERROR ");
            add_number((DWORD)value);
        }
        finish();
        close_socket(socket);
    }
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
    LOAD(connect_to, Connect, "connect");
    LOAD(sock_name, Name, "getsockname");
    LOAD(control, Control, "ioctlsocket");
    LOAD(option, Option, "getsockopt");
    LOAD(swap, Order, "htons");
    LOAD(select_of, Select, "select");
    static unsigned char data[512];
    startup(0x0202, data);
    tried("reserved", 240, 0, 0, 1);
    tried("multicast", 224, 0, 0, 1);
    tried("broadcast", 255, 255, 255, 255);
    tried("zero net", 0, 0, 0, 1);
    tried("loopback other", 127, 0, 0, 2);
    ExitProcess(42);
}
