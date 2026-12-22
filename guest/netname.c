/*
 * 名前から住所を引く getaddrinfo の、答える者のいない名前 (体験版 35b2 の Unity が通信の相手を引く形)。
 *
 * 名前は RFC 6761 で「無い」と決まっている .invalid だけを使う。どの機械でも、網につながっていてもいなくても引けない。
 * WSAStartup の前・後・WSACleanup の後の、答えと最後のエラーと書いた先を並べる。
 */
#include "out.h"

/* ADDRINFOA。 */
typedef struct info {
    int flags, family, kind, protocol;
    DWORD length;
    char *name;
    void *address;
    struct info *next;
} INFO;

IMPORT int WINAPI WSAStartup(unsigned short version, void *data);
IMPORT int WINAPI WSACleanup(void);
IMPORT int WINAPI getaddrinfo(const char *node, const char *service, const INFO *hints, INFO **found);

static void ask(const char *name, const char *node, const char *service, const INFO *hints) {
    INFO *found = (INFO *)0x11;
    DWORD answer, error;
    SetLastError(1234u);
    answer = (DWORD)getaddrinfo(node, service, hints, &found);
    error = GetLastError();
    put(name);
    put(" answer=");
    put_hex(answer);
    put(" error=");
    put_hex(error);
    put(" found=");
    put_hex((DWORD)found);
    put("\r\n");
}

static void all(const char *when) {
    /* 家族は IPv4 (2) か問わず (0)、種類は TCP (1) か UDP (2) か問わず。 */
    static const INFO STREAM = {0, 0, 1, 0, 0, NULL, NULL, NULL}, FOUR = {0, 2, 1, 6, 0, NULL, NULL, NULL}, DATAGRAM = {0, 0, 2, 0, 0, NULL, NULL, NULL}, ANY = {0, 0, 0, 0, 0, NULL, NULL, NULL};
    put(when);
    put("\r\n");
    ask("  stream", "config.example.invalid", "443", &STREAM);
    ask("  four", "config.example.invalid", "443", &FOUR);
    ask("  datagram", "config.example.invalid", "443", &DATAGRAM);
    ask("  any", "config.example.invalid", "80", &ANY);
    ask("  no.hints", "config.example.invalid", "443", NULL);
    ask("  no.service", "config.example.invalid", NULL, &STREAM);
}

void entry(void) {
    static char data[1024];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("netname: start\r\n");
    all("before");
    WSAStartup(0x0202, data);
    all("started");
    all("again");
    WSACleanup();
    all("cleaned");
    put("netname: end\r\n");
    ExitProcess(42);
}
