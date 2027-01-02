/*
 * ws2_32 の getservbyport・getservbyname・getprotobynumber・getprotobyname。Windows の表をそのまま引き出すために、全ての番号を引いて
 * 答えのあるものを書く。
 */
#include "netdb.h"

static void decimal(DWORD value) {
    char digits[12];
    int at = 11;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(digits + at);
}

static void service(const SERVENT *answer) {
    int i;
    if (answer == 0) {
        line("  null", 1);
        error_line();
        return;
    }
    decimal(htons((unsigned short)answer->port));
    put("/");
    put(answer->protocol);
    put(" ");
    put(answer->name);
    for (i = 0; answer->aliases[i] != 0; i++) {
        put(" ");
        put(answer->aliases[i]);
    }
    put("\r\n");
}

static void protocol(const PROTOENT *answer) {
    int i;
    if (answer == 0) {
        line("  null", 1);
        error_line();
        return;
    }
    decimal((DWORD)(unsigned short)answer->number);
    put(" ");
    put(answer->name);
    for (i = 0; answer->aliases[i] != 0; i++) {
        put(" ");
        put(answer->aliases[i]);
    }
    put("\r\n");
}

static void table(const char *name) {
    int port;
    text("table", name);
    for (port = 0; port < 0x10000; port++) {
        const SERVENT *answer = getservbyport(htons((unsigned short)port), name);
        if (answer != 0) {
            service(answer);
        }
    }
}

static void named(const char *name, const char *over) {
    put("service ");
    put(name);
    put(" ");
    text("over", over == 0 ? "(null)" : over);
    service(getservbyname(name, over));
}

static void numbered(int port, const char *over) {
    put("port ");
    decimal((DWORD)port);
    put(" ");
    text("over", over == 0 ? "(null)" : over);
    service(getservbyport(port, over));
}

void entry(void) {
    static WSADATA data;
    static char long_name[600];
    int number;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    WSASetLastError(MARK);
    named("http", "tcp");
    numbered(htons(80), "tcp");
    put("protocol before\r\n");
    protocol(getprotobyname("tcp"));
    protocol(getprotobynumber(6));
    WSAStartup(0x202, &data);
    WSASetLastError(MARK);
    named("http", "tcp");
    line("  success error", (DWORD)WSAGetLastError());
    named("HTTP", "TCP");
    named("www", "tcp");
    named("www-http", "tcp");
    named("http", "udp");
    named("http", 0);
    named("http", "");
    named("http", "sctp");
    named("", "tcp");
    named("nosuchservice", "tcp");
    named("domain", 0);
    named("who", 0);
    for (i = 0; i < 500; i++) {
        long_name[i] = 'a';
    }
    named(long_name, "tcp");
    numbered(htons(53), 0);
    numbered(htons(512), 0);
    numbered(htons(512), "udp");
    numbered(80, "tcp");
    numbered((int)(0x10000u | htons(80)), "tcp");
    numbered(htons(80), "");
    numbered(htons(80), "TCP");
    numbered(htons(1), "tcp");
    table("tcp");
    table("udp");
    for (number = -1; number < 300; number++) {
        const PROTOENT *answer = getprotobynumber(number);
        if (answer != 0) {
            protocol(answer);
        }
    }
    put("protocols\r\n");
    protocol(getprotobyname("tcp"));
    protocol(getprotobyname("TCP"));
    protocol(getprotobyname(""));
    protocol(getprotobyname("nosuch"));
    protocol(getprotobynumber(254));
    protocol(getprotobynumber(0x10006));
    WSACleanup();
    WSASetLastError(MARK);
    named("http", "tcp");
    protocol(getprotobynumber(6));
    ExitProcess(42);
}
