/*
 * ws2_32 の WSASend・WSARecv・WSASendTo・WSARecvFrom の、重ねた入出力を使わない呼び方。戻り値・エラー・数えたバイト数・旗と、
 * 入れ物ごとの中身を書く。受ける側は待たないソケットにして、先に送ってから読む。
 */
#include "out.h"
#include "win.h"

typedef __UINTPTR_TYPE__ SOCKET;

#define MARK 1234
#define UNTOUCHED 0xeeeeeeeeu

typedef struct {
    DWORD len;
    unsigned char *buf;
} Buffer;

IMPORT int WINAPI WSAStartup(unsigned short version, void *data);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT int WINAPI WSAGetLastError(void);
IMPORT void WINAPI WSASetLastError(int error);
IMPORT SOCKET WINAPI socket(int family, int kind, int protocol);
IMPORT int WINAPI closesocket(SOCKET socket);
IMPORT int WINAPI bind(SOCKET socket, const void *name, int length);
IMPORT int WINAPI listen(SOCKET socket, int backlog);
IMPORT int WINAPI getsockname(SOCKET socket, void *name, int *length);
IMPORT int WINAPI connect(SOCKET socket, const void *name, int length);
IMPORT SOCKET WINAPI accept(SOCKET socket, void *name, int *length);
IMPORT int WINAPI shutdown(SOCKET socket, int how);
IMPORT int WINAPI ioctlsocket(SOCKET socket, long command, DWORD *argument);
IMPORT int WINAPI WSASend(SOCKET socket, Buffer *buffers, DWORD count, DWORD *sent, DWORD flags, void *overlapped, void *routine);
IMPORT int WINAPI WSARecv(SOCKET socket, Buffer *buffers, DWORD count, DWORD *received, DWORD *flags, void *overlapped, void *routine);
IMPORT int WINAPI WSASendTo(SOCKET socket, Buffer *buffers, DWORD count, DWORD *sent, DWORD flags, const void *to, int to_length,
                            void *overlapped, void *routine);
IMPORT int WINAPI WSARecvFrom(SOCKET socket, Buffer *buffers, DWORD count, DWORD *received, DWORD *flags, void *from, int *from_length,
                              void *overlapped, void *routine);

static unsigned char store[4][16];
static Buffer buffers[4];
static unsigned char server_name[16];

static void fill(void *at, unsigned count, unsigned char byte) {
    unsigned i;
    for (i = 0; i < count; i++) {
        ((volatile unsigned char *)at)[i] = byte;
    }
}

/* 受ける入れ物を、長さ 3・0・2・10 にする。 */
static void rooms(DWORD first, DWORD second, DWORD third, DWORD fourth) {
    DWORD lengths[4];
    int i;
    lengths[0] = first;
    lengths[1] = second;
    lengths[2] = third;
    lengths[3] = fourth;
    fill(store, sizeof store, '.');
    for (i = 0; i < 4; i++) {
        buffers[i].len = lengths[i];
        buffers[i].buf = store[i];
    }
}

/* 送る入れ物を "ab"・""・"cde" にする。 */
static void words(void) {
    static unsigned char first[] = "ab";
    static unsigned char third[] = "cde";
    buffers[0].len = 2;
    buffers[0].buf = first;
    buffers[1].len = 0;
    buffers[1].buf = 0;
    buffers[2].len = 3;
    buffers[2].buf = third;
}

static void answered(int result, DWORD count) {
    DWORD error = (DWORD)WSAGetLastError();
    put(": ");
    put_hex((DWORD)result);
    put(" ");
    put_hex(error);
    put(" ");
    put_hex(count);
}

static void contents(void) {
    int i;
    for (i = 0; i < 4; i++) {
        char text[19];
        int n = 0;
        int last = 16;
        int at;
        while (last > 0 && store[i][last - 1] == '.') {
            last--;
        }
        text[n++] = ' ';
        text[n++] = '[';
        for (at = 0; at < last; at++) {
            text[n++] = (char)store[i][at];
        }
        text[n++] = ']';
        for (at = 0; at < n; at++) {
            char one[2];
            one[0] = text[at];
            one[1] = 0;
            put(one);
        }
    }
    put("\r\n");
}

static void send_with(const char *label, SOCKET s, Buffer *list, DWORD count, int counted, DWORD flags) {
    DWORD sent = UNTOUCHED;
    int result;
    WSASetLastError(MARK);
    result = WSASend(s, list, count, counted ? &sent : 0, flags, 0, 0);
    put(label);
    answered(result, sent);
    put("\r\n");
}

/* `flags` が UNTOUCHED なら旗の置き場を渡さない。 */
static void receive_with(const char *label, SOCKET s, Buffer *list, DWORD count, int counted, DWORD flags) {
    DWORD got = UNTOUCHED;
    DWORD told = flags;
    int result;
    WSASetLastError(MARK);
    result = WSARecv(s, list, count, counted ? &got : 0, flags == UNTOUCHED ? 0 : &told, 0, 0);
    put(label);
    answered(result, got);
    put(" ");
    put_hex(told);
    contents();
}

static void send_to(const char *label, SOCKET s, const void *to, int to_length, DWORD flags) {
    DWORD sent = UNTOUCHED;
    int result;
    words();
    WSASetLastError(MARK);
    result = WSASendTo(s, buffers, 3, &sent, flags, to, to_length, 0, 0);
    put(label);
    answered(result, sent);
    put("\r\n");
    Sleep(50);
}

/* `room` が負なら番地の長さの置き場を渡さない。番地は port を除いて書く。 */
static void receive_from(const char *label, SOCKET s, int named, int room, DWORD flags) {
    unsigned char from[16];
    int length = room;
    DWORD got = UNTOUCHED;
    DWORD told = flags;
    int result;
    fill(from, sizeof from, 0xee);
    WSASetLastError(MARK);
    result = WSARecvFrom(s, buffers, 4, &got, &told, named ? from : 0, room < 0 ? 0 : &length, 0, 0);
    put(label);
    answered(result, got);
    put(" ");
    put_hex(told);
    put(" ");
    put_hex((DWORD)length);
    put(" ");
    put_hex(from[0]);
    put(" ");
    put_hex(from[4]);
    contents();
}

static void loopback(unsigned char *name, unsigned short port) {
    fill(name, 16, 0);
    name[0] = 2;
    name[2] = (unsigned char)(port >> 8);
    name[3] = (unsigned char)port;
    name[4] = 127;
    name[7] = 1;
}

static SOCKET listener;
static SOCKET client;
static SOCKET server;

static void pair(void) {
    int length = 16;
    DWORD on = 1;
    listener = socket(2, 1, 6);
    client = socket(2, 1, 6);
    loopback(server_name, 0);
    bind(listener, server_name, 16);
    listen(listener, 4);
    getsockname(listener, server_name, &length);
    connect(client, server_name, 16);
    server = accept(listener, 0, 0);
    ioctlsocket(server, (long)0x8004667eu, &on);
}

static void unpair(void) {
    closesocket(server);
    closesocket(client);
    closesocket(listener);
}

static void arrive(void) {
    static unsigned char letters[] = "abcdefgh";
    Buffer one;
    DWORD sent;
    one.len = 8;
    one.buf = letters;
    WSASend(client, &one, 1, &sent, 0, 0, 0);
    Sleep(50);
}

static const DWORD flag_values[] = {0, 1, 2, 4, 8, 0x20, 0x8000, 0x10000};
/* TCP の MSG_OOB (緊急のデータ) は呼ばない。 */
static const DWORD stream_flags[] = {0, 2, 4, 8, 0x20, 0x8000, 0x10000};

static void streams(void) {
    unsigned i;
    Buffer broken;
    SOCKET s;
    put("streams\r\n");
    pair();
    words();
    send_with("send", client, buffers, 3, 1, 0);
    Sleep(50);
    rooms(3, 0, 2, 10);
    receive_with("recv", server, buffers, 4, 1, 0);
    words();
    send_with("send none", client, buffers, 0, 1, 0);
    send_with("send no list", client, 0, 1, 1, 0);
    send_with("send no list none", client, 0, 0, 1, 0);
    send_with("send uncounted", client, buffers, 3, 0, 0);
    broken.len = 2;
    broken.buf = 0;
    send_with("send broken", client, &broken, 1, 1, 0);
    send_with("send empty", client, &buffers[1], 1, 1, 0);
    Sleep(50);
    rooms(16, 0, 0, 0);
    receive_with("recv rest", server, buffers, 1, 1, 0);
    unpair();
    for (i = 0; i < sizeof stream_flags / sizeof stream_flags[0]; i++) {
        pair();
        words();
        put_hex(stream_flags[i]);
        send_with(" send flagged", client, buffers, 3, 1, stream_flags[i]);
        arrive();
        rooms(3, 0, 2, 16);
        put_hex(stream_flags[i]);
        receive_with(" recv flagged", server, buffers, 4, 1, stream_flags[i]);
        unpair();
    }
    pair();
    arrive();
    rooms(3, 0, 2, 0);
    receive_with("recv short", server, buffers, 4, 1, 0);
    rooms(16, 0, 0, 0);
    receive_with("recv no flags", server, buffers, 1, 1, UNTOUCHED);
    receive_with("recv uncounted", server, buffers, 1, 0, 0);
    receive_with("recv none", server, buffers, 0, 1, 0);
    receive_with("recv no list", server, 0, 1, 1, 0);
    receive_with("recv zero room", server, &buffers[1], 1, 1, 0);
    broken.len = 2;
    broken.buf = 0;
    receive_with("recv broken", server, &broken, 1, 1, 0);
    receive_with("recv rest", server, buffers, 1, 1, 0);
    receive_with("recv empty", server, buffers, 1, 1, 0);
    shutdown(client, 1);
    Sleep(50);
    receive_with("recv closed", server, buffers, 1, 1, 0);
    shutdown(client, 1);
    words();
    send_with("send shut", client, buffers, 3, 1, 0);
    unpair();
    s = socket(2, 1, 6);
    words();
    send_with("send unconnected", s, buffers, 3, 1, 0);
    rooms(16, 0, 0, 0);
    receive_with("recv unconnected", s, buffers, 1, 1, 0);
    closesocket(s);
}

static void datagrams(void) {
    SOCKET s = socket(2, 2, 17);
    SOCKET r = socket(2, 2, 17);
    int length = 16;
    DWORD on = 1;
    put("datagrams\r\n");
    loopback(server_name, 0);
    bind(r, server_name, 16);
    getsockname(r, server_name, &length);
    ioctlsocket(r, (long)0x8004667eu, &on);
    words();
    send_with("send unconnected", s, buffers, 3, 1, 0);
    send_to("to", s, server_name, 16, 0);
    rooms(3, 0, 2, 10);
    receive_from("from", r, 1, 16, 0);
    send_to("to short name", s, server_name, 15, 0);
    send_to("to no name", s, 0, 0, 0);
    send_to("to", s, server_name, 16, 0);
    rooms(2, 0, 2, 0);
    receive_from("from truncated", r, 1, 16, 0);
    receive_from("from after", r, 1, 16, 0);
    send_to("to", s, server_name, 16, 0);
    rooms(16, 0, 0, 0);
    receive_from("from short name", r, 1, 15, 0);
    receive_from("from no length", r, 1, -1, 0);
    receive_from("from peek", r, 1, 16, 2);
    receive_from("from unnamed", r, 0, -1, 0);
    rooms(16, 0, 0, 0);
    receive_with("recv empty", r, buffers, 1, 1, 0);
    connect(s, server_name, 16);
    words();
    send_with("send", s, buffers, 3, 1, 0);
    Sleep(50);
    rooms(1, 0, 1, 1);
    receive_with("recv truncated", r, buffers, 4, 1, 0);
    send_with("send none", s, buffers, 0, 1, 0);
    Sleep(50);
    rooms(16, 0, 0, 0);
    receive_with("recv nothing sent", r, buffers, 1, 1, 0);
    closesocket(s);
    closesocket(r);
    pair();
    send_to("stream to", client, server_name, 16, 0);
    rooms(16, 0, 0, 0);
    receive_from("stream from", server, 1, 16, 0);
    unpair();
}

/* 届いたものがある TCP の長さ 0 の入れ物と、UDP の長さ 0 と壊れた入れ物。後の受けで、残ったかを見る。TCP の壊れた入れ物は
 * 接続が切れる (WSAECONNABORTED) ので呼ばない。 */
static void pending(void) {
    Buffer broken;
    SOCKET s = socket(2, 2, 17);
    SOCKET r = socket(2, 2, 17);
    int length = 16;
    DWORD on = 1;
    unsigned i;
    broken.len = 2;
    broken.buf = 0;
    put("pending\r\n");
    pair();
    arrive();
    rooms(0, 0, 0, 0);
    receive_with("stream zero room", server, buffers, 1, 1, 0);
    rooms(16, 0, 0, 0);
    receive_with("stream rest", server, buffers, 1, 1, 0);
    unpair();
    loopback(server_name, 0);
    bind(r, server_name, 16);
    getsockname(r, server_name, &length);
    ioctlsocket(r, (long)0x8004667eu, &on);
    send_to("to", s, server_name, 16, 0);
    rooms(0, 0, 0, 0);
    receive_with("datagram zero room", r, buffers, 1, 1, 0);
    rooms(16, 0, 0, 0);
    receive_with("datagram rest", r, buffers, 1, 1, 0);
    send_to("to", s, server_name, 16, 0);
    receive_with("datagram broken", r, &broken, 1, 1, 0);
    rooms(16, 0, 0, 0);
    receive_with("datagram rest", r, buffers, 1, 1, 0);
    send_to("to", s, server_name, 16, 0);
    rooms(16, 0, 0, 0);
    receive_with("datagram uncounted", r, buffers, 1, 0, 0);
    receive_with("datagram rest", r, buffers, 1, 1, 0);
    connect(s, server_name, 16);
    words();
    send_with("datagram send uncounted", s, buffers, 3, 0, 0);
    Sleep(50);
    rooms(16, 0, 0, 0);
    receive_with("datagram rest", r, buffers, 1, 1, 0);
    for (i = 0; i < sizeof flag_values / sizeof flag_values[0]; i++) {
        words();
        put_hex(flag_values[i]);
        send_with(" datagram send flagged", s, buffers, 3, 1, flag_values[i]);
        send_to("to", s, server_name, 16, 0);
        Sleep(50);
        rooms(16, 0, 0, 0);
        put_hex(flag_values[i]);
        receive_with(" datagram recv flagged", r, buffers, 1, 1, flag_values[i]);
        rooms(16, 0, 0, 0);
        receive_with("drain", r, buffers, 1, 1, 0);
        receive_with("drain", r, buffers, 1, 1, 0);
    }
    closesocket(s);
    closesocket(r);
}

void entry(void) {
    static unsigned char data[408];
    DWORD count = UNTOUCHED;
    DWORD flags = 0;
    SOCKET s;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    words();
    send_with("before", 0, buffers, 3, 1, 0);
    WSAStartup(0x202, data);
    send_with("no socket", 0x1234, buffers, 3, 1, 0);
    rooms(16, 0, 0, 0);
    WSASetLastError(MARK);
    put("no socket recv");
    answered(WSARecv(0x1234, buffers, 1, &count, &flags, 0, 0), count);
    put("\r\n");
    s = socket(2, 1, 6);
    closesocket(s);
    send_with("closed", s, buffers, 3, 1, 0);
    streams();
    datagrams();
    pending();
    ExitProcess(42);
}
