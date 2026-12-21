/*
 * ソケットを作って閉じる縦断シナリオ (ws2_32 の socket・closesocket・WSAGetLastError・WSASetLastError・ioctlsocket・
 * setsockopt・getsockopt・getsockname・getpeername・connect・select・htons・ntohs)。体験版 35b2 (Unity 5.6) の mono.dll と
 * 本体が使う。外の機械とは話さない: 繋ぐ先は自分の機械の、誰も待っていない番号だけ。
 *
 * ハンドルの値は書かない (使える値かと、4 の倍数かだけ)。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef DWORD SOCKET;
#define INVALID_SOCKET 0xFFFFFFFFu

IMPORT int WINAPI WSAStartup(unsigned short version, void *data);
IMPORT int WINAPI WSACleanup(void);
IMPORT int WINAPI WSAGetLastError(void);
IMPORT void WINAPI WSASetLastError(int error);
IMPORT SOCKET WINAPI socket(int family, int kind, int protocol);
IMPORT int WINAPI closesocket(SOCKET socket);
IMPORT int WINAPI ioctlsocket(SOCKET socket, long command, DWORD *argument);
IMPORT int WINAPI setsockopt(SOCKET socket, int level, int option, const void *value, int length);
IMPORT int WINAPI getsockopt(SOCKET socket, int level, int option, void *value, int *length);
IMPORT int WINAPI getsockname(SOCKET socket, void *address, int *length);
IMPORT int WINAPI getpeername(SOCKET socket, void *address, int *length);
IMPORT unsigned short WINAPI htons(unsigned short value);
IMPORT unsigned short WINAPI ntohs(unsigned short value);

#define MARK 1234u

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static SOCKET open(const char *name, int family, int kind, int protocol) {
    SOCKET made;
    SetLastError(MARK);
    made = socket(family, kind, protocol);
    result(name, made == INVALID_SOCKET ? 0 : 1 + (made & 3u));
    return made;
}

static void shut(const char *name, SOCKET made) {
    SetLastError(MARK);
    result(name, (DWORD)closesocket(made));
}

static void option(const char *name, SOCKET made, int level, int which) {
    DWORD value[4] = {0xCCCCCCCCu, 0xCCCCCCCCu, 0xCCCCCCCCu, 0xCCCCCCCCu};
    int length = 4;
    SetLastError(MARK);
    result(name, (DWORD)getsockopt(made, level, which, value, &length));
    line("  value", value[0]);
    line("  length", (DWORD)length);
}

static void name_of(const char *name, SOCKET made) {
    DWORD address[7] = {0xCCCCCCCCu, 0xCCCCCCCCu, 0xCCCCCCCCu, 0xCCCCCCCCu, 0xCCCCCCCCu, 0xCCCCCCCCu, 0xCCCCCCCCu};
    int length = 28;
    SetLastError(MARK);
    result(name, (DWORD)getsockname(made, address, &length));
    line("  length", (DWORD)length);
    line("  first", address[0]);
    SetLastError(MARK);
    length = 28;
    result("  peer", (DWORD)getpeername(made, address, &length));
}

static void stream(const char *name, int family) {
    SOCKET made;
    DWORD on = 1;
    put(name);
    put(":\r\n");
    made = open("  open", family, 1, 0);
    if (made == INVALID_SOCKET) {
        return;
    }
    option("  type", made, 0xFFFF, 0x1008);
    option("  error", made, 0xFFFF, 0x1007);
    option("  nodelay", made, 6, 1);
    SetLastError(MARK);
    result("  set_nodelay", (DWORD)setsockopt(made, 6, 1, &on, 4));
    option("  nodelay.after", made, 6, 1);
    SetLastError(MARK);
    result("  nonblocking", (DWORD)ioctlsocket(made, (long)0x8004667Eu, &on));
    name_of("  name", made);
    shut("  close", made);
    shut("  close.again", made);
}

void entry(void) {
    static unsigned char data[512];
    SOCKET made;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sockopen: start\r\n");
    line("htons", htons(0x1234));
    line("ntohs", ntohs(0xABCD));
    made = open("cold", 2, 1, 0);
    SetLastError(MARK);
    result("cold.close", (DWORD)closesocket(1));
    line("startup", (DWORD)WSAStartup(0x0202, data));
    made = open("udp6", 23, 2, 0);
    shut("udp6.close", made);
    made = open("udp4", 2, 2, 0);
    shut("udp4.close", made);
    made = open("udp4.named", 2, 2, 17);
    shut("udp4.named.close", made);
    made = open("tcp4.named", 2, 1, 6);
    shut("tcp4.named.close", made);
    open("bad.family", 77, 1, 0);
    open("bad.kind", 2, 77, 0);
    open("bad.protocol", 2, 1, 17);
    open("unspecified", 0, 0, 0);
    open("unspecified.stream", 0, 1, 0);
    shut("bad.close", INVALID_SOCKET);
    stream("tcp4", 2);
    stream("tcp6", 23);
    WSASetLastError(10035);
    line("wsa.set", GetLastError());
    line("wsa.get", (DWORD)WSAGetLastError());
    line("cleanup", (DWORD)WSACleanup());
    open("after", 2, 1, 0);
    put("sockopen: end\r\n");
    ExitProcess(42);
}
