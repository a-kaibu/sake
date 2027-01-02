/*
 * ws2_32 の WSAIoctl。命令ごと、入れ物の長さと有無ごとに、戻り値・エラー・書いたバイト数と、書いた中身を書く。ハンドルの数値は
 * ソケットと同じかだけを書く。最後に、受け手のいない UDP への送信の後の受信が SIO_UDP_CONNRESET で変わるかを見る。
 */
#include "out.h"
#include "win.h"

typedef __UINTPTR_TYPE__ SOCKET;

#define INVALID_SOCKET ((SOCKET)-1)
#define MARK 1234
#define UNTOUCHED 0xeeeeeeeeu

IMPORT int WINAPI WSAStartup(unsigned short version, void *data);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT int WINAPI WSACleanup(void);
IMPORT int WINAPI WSAGetLastError(void);
IMPORT void WINAPI WSASetLastError(int error);
IMPORT SOCKET WINAPI socket(int family, int kind, int protocol);
IMPORT int WINAPI closesocket(SOCKET socket);
IMPORT int WINAPI bind(SOCKET socket, const void *name, int length);
IMPORT int WINAPI listen(SOCKET socket, int backlog);
IMPORT int WINAPI getsockname(SOCKET socket, void *name, int *length);
IMPORT int WINAPI connect(SOCKET socket, const void *name, int length);
IMPORT SOCKET WINAPI accept(SOCKET socket, void *name, int *length);
IMPORT int WINAPI sendto(SOCKET socket, const void *data, int length, int flags, const void *name, int name_length);
IMPORT int WINAPI recvfrom(SOCKET socket, void *data, int length, int flags, void *name, int *name_length);
IMPORT int WINAPI ioctlsocket(SOCKET socket, long command, DWORD *argument);
IMPORT int WINAPI WSAIoctl(SOCKET socket, DWORD code, const void *in, DWORD in_length, void *made, DWORD made_length, DWORD *returned,
                           void *overlapped, void *routine);

static unsigned char in[64];
static unsigned char made[64];

static void fill(unsigned char *at, unsigned count, unsigned char byte) {
    unsigned i;
    for (i = 0; i < count; i++) {
        ((volatile unsigned char *)at)[i] = byte;
    }
}

/* 長さ。負なら入れ物を渡さない。 */
static void call(SOCKET socket, DWORD code, int in_length, int made_length) {
    DWORD returned = UNTOUCHED;
    int result;
    unsigned i;
    unsigned count;
    put(" ");
    put_hex((DWORD)in_length);
    put(" ");
    put_hex((DWORD)made_length);
    fill(made, sizeof made, 0xee);
    WSASetLastError(MARK);
    result = WSAIoctl(socket, code, in_length < 0 ? 0 : in, in_length < 0 ? 0 : (DWORD)in_length, made_length < 0 ? 0 : made,
                      made_length < 0 ? 0 : (DWORD)made_length, &returned, 0, 0);
    put(": ");
    put_hex((DWORD)result);
    put(" ");
    put_hex((DWORD)WSAGetLastError());
    put(" ");
    put_hex(returned);
    count = sizeof made;
    while (count > 0 && made[count - 1] == 0xee) {
        count--;
    }
    if (count == sizeof(SOCKET) && *(SOCKET *)made == socket) {
        put(" self");
    } else {
        for (i = 0; i < count; i++) {
            static const char digits[] = "0123456789abcdef";
            char text[3];
            text[0] = digits[made[i] >> 4];
            text[1] = digits[made[i] & 15];
            text[2] = 0;
            put(i == 0 ? " " : "");
            put(text);
        }
    }
    put("\r\n");
}

static void loopback(unsigned char *name, unsigned short port) {
    fill(name, 16, 0);
    name[0] = 2;
    name[2] = (unsigned char)(port >> 8);
    name[3] = (unsigned char)port;
    name[4] = 127;
    name[7] = 1;
}

/* 作り立て・待ち受け・接続済み・UDP のソケット。 */
static SOCKET sockets[4];

static void open_all(void) {
    unsigned char name[16];
    int length = sizeof name;
    sockets[0] = socket(2, 1, 6);
    sockets[1] = socket(2, 1, 6);
    sockets[2] = socket(2, 1, 6);
    sockets[3] = socket(2, 2, 17);
    loopback(name, 0);
    line("bound", bind(sockets[1], name, sizeof name) == 0 && listen(sockets[1], 4) == 0);
    line("named", getsockname(sockets[1], name, &length) == 0);
    line("connected", connect(sockets[2], name, sizeof name) == 0);
}

static void close_all(void) {
    int i;
    for (i = 0; i < 4; i++) {
        closesocket(sockets[i]);
    }
}

static void code_of(DWORD code) {
    static const int in_lengths[] = {-1, 0, 1, 4, 11, 12, 16};
    static const int made_lengths[] = {-1, 0, 1, 2, 3, 4, 8, 16, 64};
    int s;
    unsigned i;
    put("code ");
    put_hex(code);
    put("\r\n");
    for (s = 0; s < 4; s++) {
        open_all();
        put("socket ");
        put_hex((DWORD)s);
        put("\r\n");
        for (i = 0; i < sizeof in_lengths / sizeof in_lengths[0]; i++) {
            fill(in, sizeof in, 0);
            in[0] = 1;
            call(sockets[s], code, in_lengths[i], 64);
        }
        for (i = 0; i < sizeof made_lengths / sizeof made_lengths[0]; i++) {
            fill(in, sizeof in, 0);
            in[0] = 1;
            call(sockets[s], code, 16, made_lengths[i]);
        }
        close_all();
    }
}

/* 入力を渡さないときの SIO_IDEAL_SEND_BACKLOG_QUERY の出力の長さと、繋がっていないソケットの FIONREAD。 */
static void short_outputs(void) {
    static const int made_lengths[] = {-1, 0, 3, 4, 8};
    int s;
    unsigned i;
    DWORD available;
    open_all();
    put("backlog\r\n");
    for (s = 0; s < 4; s++) {
        for (i = 0; i < sizeof made_lengths / sizeof made_lengths[0]; i++) {
            call(sockets[s], 0x4004747bu, -1, made_lengths[i]);
        }
    }
    put("available\r\n");
    for (s = 0; s < 4; s++) {
        available = UNTOUCHED;
        line("  result", (DWORD)ioctlsocket(sockets[s], (long)0x4004667fu, &available));
        line("  value", available);
    }
    close_all();
}

static void routing(unsigned char family, unsigned char first, int length) {
    SOCKET s = socket(2, 2, 17);
    loopback(in, 80);
    in[0] = family;
    in[4] = first;
    if (first == 0) {
        in[7] = 0;
    }
    put("route ");
    put_hex(family);
    put(" ");
    put_hex(first);
    put("\r\n");
    call(s, 0xc8000014u, length, 64);
    call(s, 0xc8000014u, length, 15);
    call(s, 0xc8000014u, length, -1);
    call(s, 0xc8000014u, -1, 64);
    closesocket(s);
    s = socket(2, 1, 6);
    call(s, 0xc8000014u, length, 64);
    closesocket(s);
}

/* 受け手のいない port へ送ってから、待たない受信をする。`size` が 0 でなければ、`value` の初めの `size` バイトを
 * SIO_UDP_CONNRESET に渡す。`late` なら送った後で渡す。 */
static void reset(DWORD value, DWORD size, int late) {
    unsigned char name[16];
    int length = sizeof name;
    char data[4];
    DWORD returned = UNTOUCHED;
    DWORD on = 1;
    SOCKET gone = socket(2, 2, 17);
    SOCKET s = socket(2, 2, 17);
    put("reset ");
    put_hex(value);
    put(" ");
    put_hex(size);
    put(" ");
    put_hex((DWORD)late);
    put("\r\n");
    loopback(name, 0);
    bind(gone, name, sizeof name);
    getsockname(gone, name, &length);
    closesocket(gone);
    if (size != 0 && !late) {
        line("  set", (DWORD)WSAIoctl(s, 0x9800000cu, &value, size, 0, 0, &returned, 0, 0));
    }
    line("  sent", (DWORD)sendto(s, "x", 1, 0, name, sizeof name));
    Sleep(200);
    if (size != 0 && late) {
        line("  set", (DWORD)WSAIoctl(s, 0x9800000cu, &value, size, 0, 0, &returned, 0, 0));
    }
    ioctlsocket(s, (long)0x8004667eu, &on);
    WSASetLastError(MARK);
    line("  received", (DWORD)recvfrom(s, data, sizeof data, 0, 0, 0));
    line("  error", (DWORD)WSAGetLastError());
    closesocket(s);
}

void entry(void) {
    static unsigned char data[408];
    static const DWORD codes[] = {0x8004667eu, 0x4004667fu, 0x40047307u, 0x98000004u, 0x9800000cu, 0x9800000fu, 0x48000022u, 0x4800001bu,
                                  0x4800001cu, 0x4800001du, 0x4004747bu, 0x98000010u, 0x98000017u, 0x28000002u, 0xc8000006u};
    unsigned i;
    DWORD returned = UNTOUCHED;
    SOCKET s;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    WSASetLastError(MARK);
    put("before");
    call(0, 0x4004667fu, 0, 4);
    WSAStartup(0x202, data);
    put("none");
    call(0x1234, 0x4004667fu, 0, 4);
    s = socket(2, 1, 6);
    WSASetLastError(MARK);
    line("nowhere", (DWORD)WSAIoctl(s, 0x4004667fu, 0, 0, made, 4, 0, 0, 0));
    line("  error", (DWORD)WSAGetLastError());
    line("  returned", returned);
    closesocket(s);
    put("closed");
    call(s, 0x4004667fu, 0, 4);
    for (i = 0; i < sizeof codes / sizeof codes[0]; i++) {
        code_of(codes[i]);
    }
    routing(2, 127, 16);
    routing(2, 127, 15);
    routing(2, 0, 16);
    routing(9, 127, 16);
    short_outputs();
    reset(0, 0, 0);
    reset(0, 4, 0);
    reset(1, 4, 0);
    reset(0, 1, 0);
    reset(0x100, 4, 0);
    reset(0, 4, 1);
    WSACleanup();
    ExitProcess(42);
}
