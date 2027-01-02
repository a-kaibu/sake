/*
 * ws2_32 の getservbyport・getservbyname・getprotobynumber・getprotobyname。表は初めの測定で 65536 個の全ての port を tcp と udp で
 * 引いて取り出した (32bit では 2 分を超えるので、ここでは 1200 未満の全てと、それより上で答えのあった port とその隣を引く)。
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

#define SWEPT 1200

static const unsigned short high[] = {
    1270, 1433, 1434, 1477, 1478, 1512, 1524, 1607, 1701, 1711,
    1723, 1731, 1745, 1755, 1801, 1812, 1813, 1863, 1900, 1944,
    2049, 2053, 2106, 2177, 2234, 2382, 2383, 2393, 2394, 2460,
    2504, 2525, 2701, 2702, 2703, 2704, 2725, 2869, 3020, 3074,
    3126, 3132, 3268, 3269, 3343, 3389, 3535, 3540, 3544, 3587,
    3702, 3776, 3847, 3882, 3935, 4350, 4500, 5355, 5357, 5358,
    5678, 5679, 5720, 6073, 7680, 9535, 9753, 11320, 47624,
};

static void looked_up(int port, const char *over) {
    const SERVENT *answer = getservbyport(htons((unsigned short)port), over);
    if (answer != 0) {
        service(answer);
    }
}

static void table(const char *name, const char *over) {
    int port;
    unsigned i;
    text("table", name);
    for (port = 0; port < SWEPT; port++) {
        looked_up(port, over);
    }
    for (i = 0; i < sizeof high / sizeof high[0]; i++) {
        for (port = high[i] - 1; port <= high[i] + 1; port++) {
            looked_up(port, over);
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
    table("tcp", "tcp");
    table("udp", "udp");
    table("any", 0);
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
    protocol(getprotobyname("Ipv6-Icmp"));
    protocol(getprotobyname("ip "));
    {
        const void *served = getservbyname("http", "tcp");
        const void *other = getservbyname("domain", "udp");
        const void *numbered_protocol = getprotobynumber(6);
        const void *named_protocol = getprotobyname("udp");
        const void *hosted = gethostbyname("10.1.2.3");
        line("service block kept", served == other);
        line("protocol block kept", numbered_protocol == named_protocol);
        line("service is protocol", served == numbered_protocol);
        line("service is host", served == hosted);
        line("protocol is host", numbered_protocol == hosted);
    }
    WSACleanup();
    WSASetLastError(MARK);
    named("http", "tcp");
    protocol(getprotobynumber(6));
    ExitProcess(42);
}
