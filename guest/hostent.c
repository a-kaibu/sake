/*
 * ws2_32 の gethostbyname・gethostbyaddr。この機械の名前と住所は機械ごとに違うので、名前が自分の名前かと、住所の数が 0 でないかだけを
 * 書く。
 */
#include "netdb.h"

static char host[300];

static int folded(int unit) {
    return unit >= 'A' && unit <= 'Z' ? unit + 32 : unit;
}

/* 名前がこの機械の名前なら 1、この機械の名前に続きが付くなら 2。 */
static int own(const char *name) {
    int i;
    for (i = 0; host[i] != 0; i++) {
        if (folded(name[i]) != folded(host[i])) {
            return 0;
        }
    }
    return name[i] == 0 ? 1 : name[i] == '.' ? 2 : 0;
}

static void address_line(const unsigned char *bytes, int length) {
    DWORD value = 0;
    int i;
    for (i = 0; i < length; i++) {
        value = value << 8 | bytes[i];
        if (i % 4 == 3) {
            line("  address", value);
            value = 0;
        }
    }
}

/* `hidden` なら住所を書かない。 */
static void found(const HOSTENT *answer, int hidden) {
    int i;
    int count = 0;
    line("  null", answer == 0);
    error_line();
    if (answer == 0) {
        return;
    }
    if (own(answer->name)) {
        line("  own", (DWORD)own(answer->name));
    } else {
        text("  name", answer->name);
    }
    for (i = 0; answer->aliases[i] != 0; i++) {
        if (hidden || own(answer->aliases[i])) {
            line("  own alias", (DWORD)own(answer->aliases[i]));
        } else {
            text("  alias", answer->aliases[i]);
        }
    }
    line("  type", (DWORD)answer->type);
    line("  length", (DWORD)answer->length);
    while (answer->addresses[count] != 0) {
        count++;
    }
    if (hidden) {
        line("  some", count > 0);
        return;
    }
    for (i = 0; i < count; i++) {
        address_line((const unsigned char *)answer->addresses[i], answer->length);
    }
}

static void by_name(const char *name, int hidden) {
    text("name", name == 0 ? "(null)" : name);
    found(gethostbyname(name), hidden);
}

static void by_address(const char *label, const void *address, int length, int type) {
    put(label);
    put("\r\n");
    found(gethostbyaddr(address, length, type), 0);
}

void entry(void) {
    static WSADATA data;
    static char long_name[1500];
    static const unsigned char loopback[16] = {127, 0, 0, 1};
    static const unsigned char other[16] = {127, 0, 0, 2};
    static const unsigned char any[16] = {0, 0, 0, 0};
    static const unsigned char documentation[16] = {192, 0, 2, 1};
    static const unsigned char six[16] = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1};
    HOSTENT *first;
    HOSTENT *second;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    WSASetLastError(MARK);
    by_name("localhost", 0);
    by_address("address before", loopback, 4, 2);
    WSAStartup(0x202, &data);
    gethostname(host, sizeof host);
    WSASetLastError(MARK);
    by_name("localhost", 0);
    by_name("LocalHost", 0);
    by_name("localhost.", 0);
    by_name("127.0.0.1", 0);
    by_name("10.1.2.3", 0);
    by_name("1.2.3", 0);
    by_name("1.2", 0);
    by_name("7", 0);
    by_name("0x7f.0.0.1", 0);
    by_name("010.0.0.1", 0);
    by_name("10.01.2.3", 0);
    by_name("10.0.0.09", 0);
    by_name("1.2.3.00", 0);
    by_name("1.2.3.004", 0);
    by_name("1.2.3.4.", 0);
    by_name("1.2.3.4.5", 0);
    by_name("1.2.3.-1", 0);
    by_name("255.255.255.255", 0);
    by_name("0.0.0.0", 0);
    by_name("256.1.1.1", 0);
    by_name("1.2.3.4 ", 0);
    by_name(" 1.2.3.4", 0);
    by_name("::1", 0);
    by_name("nosuchhost.invalid", 0);
    by_name("a b", 0);
    by_name("..", 0);
    for (i = 0; i < 1400; i++) {
        long_name[i] = 'a';
    }
    put("long\r\n");
    found(gethostbyname(long_name), 0);
    put("empty\r\n");
    found(gethostbyname(""), 1);
    put("null\r\n");
    found(gethostbyname(0), 1);
    put("own\r\n");
    found(gethostbyname(host), 1);
    first = gethostbyname("localhost");
    second = gethostbyname("10.1.2.3");
    line("same block", first == second);
    WSASetLastError(MARK);
    by_address("loopback", loopback, 4, 2);
    by_address("loopback two", other, 4, 2);
    by_address("any", any, 4, 2);
    by_address("documentation", documentation, 4, 2);
    by_address("six", six, 16, 23);
    by_address("short", loopback, 3, 2);
    by_address("long", loopback, 16, 2);
    by_address("six short", six, 4, 23);
    by_address("family", loopback, 4, 99);
    by_address("unspecified", loopback, 4, 0);
    by_address("null", 0, 4, 2);
    by_address("none", loopback, 0, 2);
    by_address("negative", loopback, -1, 2);
    by_address("six long", six, 17, 23);
    by_address("six any", any, 16, 23);
    by_address("six null", 0, 16, 23);
    by_address("length first", 0, 3, 23);
    first = gethostbyname("10.1.2.3");
    second = gethostbyaddr(loopback, 4, 2);
    line("shared block", first == second);
    by_name("www.github.com", 0);
    WSACleanup();
    WSASetLastError(MARK);
    by_name("localhost", 0);
    ExitProcess(42);
}
