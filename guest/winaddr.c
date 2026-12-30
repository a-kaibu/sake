/*
 * getaddrinfo の、数の住所と localhost と名前の無い引き方 (ws2_32)。機械の外へは問わない。この機械の名前は機械ごとに違うので、
 * 正しい名前が GetComputerNameExW の DNS のホスト名と同じなら "host" と書く。
 */
#include "row.h"

typedef void *HMODULE;
typedef unsigned short WORD;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);

typedef struct Info {
    int flags;
    int family;
    int socktype;
    int protocol;
    __SIZE_TYPE__ length;
    char *canonical;
    unsigned char *address;
    struct Info *next;
} Info;

typedef int(WINAPI *Startup)(WORD version, void *data);
typedef int(WINAPI *Error)(void);
typedef void(WINAPI *SetError)(int error);
typedef int(WINAPI *Resolve)(const char *node, const char *service, const Info *hints, Info **found);
typedef void(WINAPI *Release)(Info *found);

typedef int(WINAPI *ComputerName)(int format, unsigned short *buffer, DWORD *size);

static char host[256];

static int same(const char *left, const char *right) {
    while (*left != 0 && (*left | 32) == (*right | 32)) {
        left++;
        right++;
    }
    return *left == *right;
}

static Error last_error;
static SetError set_error;
static Resolve resolve;
static Release release;

static void quoted(const char *text) {
    if (text == NULL) {
        add('-');
        return;
    }
    add('"');
    add_text(text);
    add('"');
}

static void tried(const char *node, const char *service, int hinted, int flags, int family, int socktype, int protocol) {
    Info hints = {flags, family, socktype, protocol, 0, NULL, NULL, NULL};
    Info *found = (Info *)1;
    quoted(node);
    add(' ');
    quoted(service);
    if (hinted) {
        add(' ');
        add_number((DWORD)flags);
        add(',');
        add_number((DWORD)family);
        add(',');
        add_number((DWORD)socktype);
        add(',');
        add_number((DWORD)protocol);
    }
    set_error(MARK);
    int result = resolve(node, service, hinted ? &hints : NULL, &found);
    add_text(" =");
    add_number((DWORD)result);
    add_error((DWORD)last_error());
    if (result != 0) {
        add_text(found == NULL ? " null" : " kept");
        finish();
        return;
    }
    int count = 0;
    for (Info *at = found; at != NULL && count < 8; at = at->next, count++) {
        add_text(" [");
        add_number((DWORD)at->flags);
        add(' ');
        add_number((DWORD)at->family);
        add(' ');
        add_number((DWORD)at->socktype);
        add(' ');
        add_number((DWORD)at->protocol);
        add(' ');
        add_number(at->length);
        add(' ');
        if (at->canonical != NULL && same(at->canonical, host)) {
            add_text("host");
        } else {
            quoted(at->canonical);
        }
        add(' ');
        for (DWORD byte = 0; byte < at->length && byte < 28; byte++) {
            add_hex(at->address[byte], 2);
        }
        add(']');
    }
    finish();
    release(found);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HMODULE ws2 = LoadLibraryA("ws2_32.dll");
#define LOAD(name, type, symbol) name = (type)GetProcAddress(ws2, symbol)
    Startup startup;
    LOAD(startup, Startup, "WSAStartup");
    LOAD(last_error, Error, "WSAGetLastError");
    LOAD(set_error, SetError, "WSASetLastError");
    resolve = (Resolve)GetProcAddress(ws2, "getaddrinfo");
    release = (Release)GetProcAddress(ws2, "freeaddrinfo");
    static unsigned char data[512];
    DWORD size = sizeof(host) - 1;
    ComputerName computer = (ComputerName)GetProcAddress(LoadLibraryA("kernel32.dll"), "GetComputerNameExW");
    static unsigned short wide[256];
    computer(1, wide, &size);
    for (DWORD at = 0; at < size; at++) {
        host[at] = (char)wide[at];
    }
    tried("127.0.0.1", "80", 0, 0, 0, 0, 0);
    startup(0x0202, data);

    static const char *const nodes[] = {"127.0.0.1", "10.1.2.3", "0.0.0.0", "255.255.255.255", "127.1", "10.1.258", "2130706433", "0x7f.0.0.1", "010.0.0.1", "1.2.3.4.5", "256.0.0.1", " 127.0.0.1", "127.0.0.1 ", "localhost", "LocalHost", "localhost.", "::1", "::ffff:10.1.2.3", "fe80::1%2", "[::1]"};
    for (DWORD at = 0; at < sizeof(nodes) / sizeof(nodes[0]); at++) {
        tried(nodes[at], "80", 0, 0, 0, 0, 0);
        tried(nodes[at], NULL, 1, 0, 2, 1, 6);
    }
    static const char *const numeric[] = {"127.1", "10.1.258", "2130706433", "0x7f.0.0.1", "010.0.0.1", "0177.1", "1.2.3.4.5", "256.0.0.1", " 127.0.0.1", "127.0.0.1 ", "127.0.0.1x", "127.0.0.1.", "4294967295", "4294967296", "1.16777216", "::", "1:2:3:4:5:6:7:8", "2001:db8::192.0.2.1", "::1%5", "::1%", "[::1]:80", "[::1]:81", "[10.1.2.3]", "10.1.2.3:80", "[::1", "0:0:0:0:0:0:0:1", "ABCD::EF", ":::1"};
    for (DWORD at = 0; at < sizeof(numeric) / sizeof(numeric[0]); at++) {
        tried(numeric[at], "80", 1, 4, 0, 1, 0);
        tried(numeric[at], "80", 1, 6, 0, 1, 0);
    }
    static const char *const services[] = {NULL, "", "0", "80", "65535", "65536", "99999999999", "-1", "-2", "-65535", "4294967295", "4294967296", "-4294967295", "-4294967297", "+80", "+-1", "-", "+", " ", " 80", "\t80", "\n80", "- 1", "  +080", "80 ", "0x50", "080", "http", "HTTP", "Http", "https", "ftp", "domain", "telnet", "smtp", "epmap", "nosuchservice", "openvpn", "80x", "tftp", "ntp", "snmp", "www", "WWW-HTTP", "kerberos-sec", "krb5", "sink", "null", "source", "ttytst", "mail", "name", "mcom", "shell", "syslog", "who", "ms-wbt-server", "quote", "wsd", "directplaysrvr", "activesync", "man"};
    for (DWORD at = 0; at < sizeof(services) / sizeof(services[0]); at++) {
        for (int socktype = 0; socktype <= 3; socktype++) {
            tried("10.1.2.3", services[at], 1, 0, 0, socktype, 0);
        }
    }
    tried("10.1.2.3", "http", 1, 0, 0, 0, 17);
    tried("10.1.2.3", "http", 1, 0, 0, 1, 17);
    for (int socktype = 0; socktype <= 5; socktype++) {
        static const int protocols[] = {0, 6, 255};
        for (DWORD at = 0; at < sizeof(protocols) / sizeof(protocols[0]); at++) {
            tried("10.1.2.3", "80", 1, 0, 0, socktype, protocols[at]);
        }
    }
    static const int families[] = {0, 2, 23, 1, 3};
    for (DWORD at = 0; at < sizeof(families) / sizeof(families[0]); at++) {
        tried("10.1.2.3", "80", 1, 0, families[at], 1, 6);
        tried("::1", "80", 1, 0, families[at], 1, 6);
        tried("localhost", "80", 1, 0, families[at], 1, 6);
        tried(NULL, "80", 1, 0, families[at], 1, 6);
        tried(NULL, "80", 1, 1, families[at], 1, 6);
    }
    static const int flags[] = {1, 2, 4, 8, 6, 0x10, 0x100, 0x400, 0x800, 0x1000, 0x4000, (int)0x80000000};
    for (DWORD at = 0; at < sizeof(flags) / sizeof(flags[0]); at++) {
        tried("10.1.2.3", "80", 1, flags[at], 0, 1, 0);
        tried("10.1.2.3", "http", 1, flags[at], 2, 1, 0);
        tried("localhost", "80", 1, flags[at], 2, 1, 0);
        tried("127.1", "80", 1, flags[at], 2, 1, 0);
        tried(NULL, "80", 1, flags[at], 2, 1, 0);
    }
    tried("10.1.2.3", NULL, 1, 2, 0, 1, 0);
    tried("10.1.2.3", "0", 1, 2, 0, 0, 0);
    tried("::1", "80", 1, 2, 0, 1, 0);
    tried("::1", NULL, 1, 2, 0, 1, 0);
    tried("fe80::1%2", "80", 1, 2, 0, 1, 0);
    tried("::ffff:10.1.2.3", "80", 1, 2, 0, 1, 0);
    tried("2001:db8:0:0:1:0:0:1", "80", 1, 2, 0, 1, 0);
    tried("1:0:0:2:0:0:0:3", NULL, 1, 2, 0, 1, 0);
    tried("localhost", "80", 1, 2, 0, 1, 0);
    tried("localhost", "80", 1, 2, 23, 1, 0);
    tried(NULL, NULL, 0, 0, 0, 0, 0);
    tried(NULL, NULL, 1, 1, 2, 1, 0);
    tried(NULL, "0", 1, 1, 2, 1, 0);
    tried(NULL, "80", 0, 0, 0, 0, 0);
    tried(NULL, "http", 0, 0, 0, 0, 0);
    tried("localhost", NULL, 0, 0, 0, 0, 0);
    tried("10.1.2.3", "nosuch", 1, 0, 1, 1, 0);
    tried("10.1.2.3", "nosuch", 1, 0, 0, 4, 0);
    tried("10.1.2.3", "80", 1, 0, 1, 4, 0);
    tried("10.1.2.3", "http", 1, 8, 1, 2, 0);
    tried("nosuch.invalid", "nosuch", 0, 0, 0, 0, 0);
    tried("nosuch.invalid", "80", 1, 0, 1, 0, 0);
    tried("nosuch.invalid", "80", 1, 2, 2, 1, 6);
    tried("nosuch.invalid", "80", 1, 0, 23, 1, 6);
    tried("nosuch.invalid", "http", 1, 1, 0, 0, 0);
    Info *found = (Info *)1;
    for (int field = 0; field < 4; field++) {
        Info hints = {0, 2, 1, 6, field == 0 ? 16u : 0u, field == 1 ? (char *)data : NULL, field == 2 ? data : NULL, field == 3 ? (Info *)data : NULL};
        found = (Info *)1;
        set_error(MARK);
        int result = resolve("10.1.2.3", "80", &hints, &found);
        add_text("field ");
        add_number((DWORD)field);
        add_text(" =");
        add_number((DWORD)result);
        add_error((DWORD)last_error());
        add_text(found == NULL ? " null" : " kept");
        finish();
        if (result == 0) {
            release(found);
        }
    }
    set_error(MARK);
    release(NULL);
    add_text("free null");
    add_error((DWORD)last_error());
    finish();
    ExitProcess(42);
}
