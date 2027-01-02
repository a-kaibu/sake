/*
 * ws2_32 の WSAEventSelect と WSAEnumNetworkEvents。自分の機械の中の TCP と UDP で、記録される network event とエラー番号、
 * 記録し直される条件、イベントの合図、待たないソケットになることを書く。選ばれる port は毎回違うので書かない。
 */
#include "out.h"

typedef __UINTPTR_TYPE__ SOCKET;

typedef struct {
    unsigned short version;
    unsigned char rest[400];
} WSADATA;

typedef struct {
    unsigned short family;
    unsigned short port;
    unsigned char address[4];
    unsigned char zero[8];
} Internet;

typedef struct {
    long events;
    int error[10];
} Network;

IMPORT int WINAPI WSAStartup(unsigned short version, WSADATA *data);
IMPORT int WINAPI WSACleanup(void);
IMPORT void WINAPI WSASetLastError(int error);
IMPORT int WINAPI WSAGetLastError(void);
IMPORT SOCKET WINAPI socket(int family, int kind, int protocol);
IMPORT int WINAPI closesocket(SOCKET s);
IMPORT int WINAPI bind(SOCKET s, const void *name, int length);
IMPORT int WINAPI listen(SOCKET s, int backlog);
IMPORT SOCKET WINAPI accept(SOCKET s, void *name, int *length);
IMPORT int WINAPI connect(SOCKET s, const void *name, int length);
IMPORT int WINAPI getsockname(SOCKET s, void *name, int *length);
IMPORT int WINAPI send(SOCKET s, const char *data, int length, int flags);
IMPORT int WINAPI recv(SOCKET s, char *data, int length, int flags);
IMPORT int WINAPI sendto(SOCKET s, const char *data, int length, int flags, const void *to, int tolength);
IMPORT int WINAPI recvfrom(SOCKET s, char *data, int length, int flags, void *from, int *fromlength);
IMPORT int WINAPI shutdown(SOCKET s, int how);
IMPORT int WINAPI ioctlsocket(SOCKET s, long command, DWORD *argument);
IMPORT HANDLE WINAPI WSACreateEvent(void);
IMPORT int WINAPI WSACloseEvent(HANDLE event);
IMPORT int WINAPI WSAResetEvent(HANDLE event);
IMPORT DWORD WINAPI WSAWaitForMultipleEvents(DWORD count, const HANDLE *events, int all, DWORD millis, int alertable);
IMPORT int WINAPI WSAEventSelect(SOCKET s, HANDLE event, long events);
IMPORT int WINAPI WSAEnumNetworkEvents(SOCKET s, HANDLE event, Network *out);
IMPORT void WINAPI Sleep(DWORD millis);
IMPORT HANDLE WINAPI CreateMutexW(void *security, int owned, const void *name);

#define MARK 1234
#define FIONBIO ((long)0x8004667E)
#define FD_READ 1
#define FD_WRITE 2
#define FD_OOB 4
#define FD_ACCEPT 8
#define FD_CONNECT 16
#define FD_CLOSE 32
#define ALL (FD_READ | FD_WRITE | FD_OOB | FD_ACCEPT | FD_CONNECT | FD_CLOSE)
#define NOTHING ((SOCKET)~(SOCKET)0)

static char buffer[65536];

static void asked(const char *label, DWORD answer) {
    line(label, answer);
    line("  error", (DWORD)WSAGetLastError());
    WSASetLastError(MARK);
}

/* イベントが立つまで (長くても `millis`) 待った答え。 */
static void waited(const char *label, HANDLE event, DWORD millis) {
    asked(label, WSAWaitForMultipleEvents(1, &event, 0, millis, 0));
}

/* 記録を取り出して書く。立っていた種類のエラー番号も書く。 */
static void enumerated(const char *label, SOCKET s, HANDLE event) {
    Network out_events;
    int i;
    out_events.events = 0x5a5a;
    for (i = 0; i < 10; i++) {
        out_events.error[i] = 0x5a5a;
    }
    asked(label, (DWORD)WSAEnumNetworkEvents(s, event, &out_events));
    line("  events", (DWORD)out_events.events);
    for (i = 0; i < 6; i++) {
        if (out_events.events & (1 << i)) {
            line("  bit", (DWORD)i);
            line("  code", (DWORD)out_events.error[i]);
        }
    }
}

static Internet here(unsigned short port) {
    Internet made = {2, port, {127, 0, 0, 1}, {0}};
    return made;
}

static SOCKET tcp(void) {
    return socket(2, 1, 0);
}

static SOCKET udp(void) {
    return socket(2, 2, 0);
}

/* `s` を 127.0.0.1 の空いた port に結び、その番地を返す。 */
static Internet bound(SOCKET s) {
    Internet name = here(0);
    int length = sizeof name;
    bind(s, &name, sizeof name);
    getsockname(s, &name, &length);
    return name;
}

static void refusals(void) {
    SOCKET s = tcp();
    HANDLE event = WSACreateEvent();
    HANDLE closed = WSACreateEvent();
    HANDLE mutex = CreateMutexW(0, 0, 0);
    Network found;
    WSACloseEvent(closed);
    WSASetLastError(MARK);
    asked("bad socket", (DWORD)WSAEventSelect((SOCKET)0x12345678, event, FD_READ));
    asked("null event", (DWORD)WSAEventSelect(s, 0, FD_READ));
    asked("closed event", (DWORD)WSAEventSelect(s, closed, FD_READ));
    asked("mutex event", (DWORD)WSAEventSelect(s, mutex, FD_READ));
    asked("cancel null", (DWORD)WSAEventSelect(s, 0, 0));
    asked("cancel event", (DWORD)WSAEventSelect(s, event, 0));
    asked("unknown bits", (DWORD)WSAEventSelect(s, event, 0x7fff0000));
    asked("enum bad", (DWORD)WSAEnumNetworkEvents((SOCKET)0x12345678, 0, &found));
    asked("enum bad event", (DWORD)WSAEnumNetworkEvents(s, closed, &found));
    asked("enum null out", (DWORD)WSAEnumNetworkEvents(s, 0, 0));
    enumerated("enum unselected", s, 0);
    found.error[7] = 0x5a5a;
    WSAEnumNetworkEvents(s, 0, &found);
    line("  idle", (DWORD)found.error[7]);
    WSASetLastError(MARK);
    closesocket(s);
    WSACloseEvent(event);
}

static void streams(void) {
    SOCKET listener = tcp();
    SOCKET client = tcp();
    SOCKET other = tcp();
    SOCKET served;
    SOCKET second;
    HANDLE accepting = WSACreateEvent();
    HANDLE talking = WSACreateEvent();
    HANDLE serving = WSACreateEvent();
    Internet name = bound(listener);
    DWORD off = 0;
    listen(listener, 5);
    WSASetLastError(MARK);
    asked("select listener", (DWORD)WSAEventSelect(listener, accepting, FD_ACCEPT));
    asked("accept early", accept(listener, 0, 0) != NOTHING);
    enumerated("listener none", listener, 0);
    asked("select client", (DWORD)WSAEventSelect(client, talking, ALL));
    enumerated("client none", client, 0);
    asked("connect", (DWORD)connect(client, &name, sizeof name));
    asked("blocking", (DWORD)ioctlsocket(client, FIONBIO, &off));
    waited("accept waits", accepting, 5000);
    waited("connect waits", talking, 5000);
    Sleep(100);
    enumerated("listener", listener, accepting);
    waited("accept reset", accepting, 0);
    enumerated("listener again", listener, 0);
    connect(other, &name, sizeof name);
    WSASetLastError(MARK);
    waited("second pending", accepting, 100);
    enumerated("no second record", listener, 0);
    served = accept(listener, 0, 0);
    asked("accept", served != NOTHING);
    waited("rearmed", accepting, 5000);
    enumerated("listener rearmed", listener, accepting);
    second = accept(listener, 0, 0);
    asked("accept second", second != NOTHING);
    enumerated("listener drained", listener, accepting);
    enumerated("client", client, 0);
    waited("client kept", talking, 0);
    enumerated("client taken", client, talking);
    waited("client lowered", talking, 0);
    enumerated("inherited", served, 0);
    asked("select served", (DWORD)WSAEventSelect(served, serving, FD_READ | FD_CLOSE));
    enumerated("served selected", served, 0);
    asked("recv early", (DWORD)recv(client, buffer, 16, 0));
    asked("server send", (DWORD)send(served, "hello", 5, 0));
    waited("data", talking, 5000);
    enumerated("read", client, talking);
    asked("more", (DWORD)send(served, "again", 5, 0));
    waited("not again", talking, 100);
    enumerated("no new read", client, 0);
    asked("part", (DWORD)recv(client, buffer, 1, 0));
    waited("left over", talking, 5000);
    enumerated("read left", client, talking);
    asked("rest", (DWORD)recv(client, buffer, 64, 0));
    enumerated("read empty", client, talking);
    asked("peek send", (DWORD)send(served, "x", 1, 0));
    waited("peek data", talking, 5000);
    enumerated("peek read", client, talking);
    asked("peek", (DWORD)recv(client, buffer, 16, 2));
    Sleep(100);
    enumerated("after peek", client, talking);
    asked("consume", (DWORD)recv(client, buffer, 16, 0));
    asked("reselect", (DWORD)WSAEventSelect(client, talking, ALL));
    Sleep(100);
    enumerated("reselected", client, talking);
    asked("last", (DWORD)send(served, "bye", 3, 0));
    asked("close served", (DWORD)closesocket(served));
    Sleep(100);
    enumerated("peer closed", client, talking);
    asked("drain", (DWORD)recv(client, buffer, 64, 0));
    Sleep(100);
    enumerated("after drain", client, talking);
    asked("end", (DWORD)recv(client, buffer, 64, 0));
    enumerated("after end", client, talking);
    asked("select other", (DWORD)WSAEventSelect(second, serving, FD_READ | FD_CLOSE));
    asked("half close", (DWORD)shutdown(other, 1));
    waited("fin", serving, 5000);
    enumerated("fin", second, serving);
    asked("cancel", (DWORD)WSAEventSelect(second, 0, 0));
    asked("blocking again", (DWORD)ioctlsocket(second, FIONBIO, &off));
    closesocket(second);
    closesocket(other);
    closesocket(client);
    closesocket(listener);
    WSACloseEvent(accepting);
    WSACloseEvent(talking);
    WSACloseEvent(serving);
}

/* つながった後の初めての選択、選び直し、受け付けたソケットの引き継ぎ、閉じた後の選択、送りが詰まった後の書ける記録。 */
static void joined(void) {
    SOCKET listener = tcp();
    SOCKET client = tcp();
    SOCKET late = tcp();
    SOCKET served;
    SOCKET third;
    HANDLE first = WSACreateEvent();
    HANDLE second = WSACreateEvent();
    Internet name = bound(listener);
    DWORD on = 1;
    int i;
    listen(listener, 5);
    connect(client, &name, sizeof name);
    Sleep(100);
    WSASetLastError(MARK);
    asked("select pending", (DWORD)WSAEventSelect(listener, first, ALL));
    enumerated("pending listener", listener, first);
    served = accept(listener, 0, 0);
    asked("accept", served != NOTHING);
    Sleep(100);
    enumerated("child inherited", served, first);
    asked("child recv", (DWORD)recv(served, buffer, 16, 0));
    asked("select joined", (DWORD)WSAEventSelect(client, second, ALL));
    enumerated("joined client", client, second);
    asked("select again", (DWORD)WSAEventSelect(client, second, ALL));
    enumerated("joined again", client, second);
    asked("select other event", (DWORD)WSAEventSelect(client, first, ALL));
    enumerated("joined other", client, first);
    asked("cancel", (DWORD)WSAEventSelect(client, 0, 0));
    asked("select after cancel", (DWORD)WSAEventSelect(client, second, ALL));
    enumerated("after cancel", client, second);
    asked("send", (DWORD)send(served, "data", 4, 0));
    Sleep(100);
    asked("select with data", (DWORD)WSAEventSelect(client, first, ALL));
    enumerated("with data", client, first);
    closesocket(served);
    Sleep(100);
    enumerated("closed with data", client, second);
    asked("partial", (DWORD)recv(client, buffer, 1, 0));
    enumerated("partial after close", client, first);
    asked("select closed", (DWORD)WSAEventSelect(client, second, ALL));
    enumerated("selected closed", client, second);
    closesocket(client);
    connect(late, &name, sizeof name);
    Sleep(100);
    third = accept(listener, 0, 0);
    asked("accept late", third != NOTHING);
    enumerated("late child", third, first);
    ioctlsocket(late, FIONBIO, &on);
    for (i = 0; i < 1000 && send(late, buffer, sizeof buffer, 0) > 0; i++) {
    }
    asked("filled", i < 1000);
    asked("select full", (DWORD)WSAEventSelect(late, second, FD_WRITE));
    Sleep(100);
    enumerated("full", late, second);
    asked("send full", (DWORD)send(late, buffer, sizeof buffer, 0));
    for (i = 0; i < 100000; i++) {
        int got = recv(third, buffer, sizeof buffer, 0);
        if (got <= 0) {
            if (WSAWaitForMultipleEvents(1, &second, 0, 200, 0) == 0) {
                break;
            }
            Sleep(10);
        }
    }
    enumerated("drained", late, second);
    closesocket(third);
    closesocket(late);
    closesocket(listener);
    WSACloseEvent(first);
    WSACloseEvent(second);
}

/* 取り出す前の選び直しと、手で下ろしたイベントに次の出来事が合図するか。 */
static void again(void) {
    SOCKET listener = tcp();
    SOCKET client = tcp();
    SOCKET served;
    HANDLE event = WSACreateEvent();
    Internet name = bound(listener);
    listen(listener, 5);
    connect(client, &name, sizeof name);
    served = accept(listener, 0, 0);
    Sleep(100);
    WSASetLastError(MARK);
    asked("select fresh", (DWORD)WSAEventSelect(client, event, ALL));
    asked("select before enum", (DWORD)WSAEventSelect(client, event, ALL));
    waited("event kept", event, 100);
    enumerated("kept records", client, event);
    asked("select write only", (DWORD)WSAEventSelect(client, event, FD_READ));
    asked("one", (DWORD)send(served, "1", 1, 0));
    waited("one arrives", event, 5000);
    asked("lower", (DWORD)WSAResetEvent(event));
    asked("two", (DWORD)send(served, "2", 1, 0));
    waited("two arrives", event, 200);
    asked("take all", (DWORD)recv(client, buffer, 64, 0));
    enumerated("taken records", client, event);
    asked("three", (DWORD)send(served, "3", 1, 0));
    Sleep(100);
    asked("select close only", (DWORD)WSAEventSelect(client, event, FD_CLOSE));
    enumerated("masked out", client, event);
    closesocket(served);
    closesocket(client);
    closesocket(listener);
    WSACloseEvent(event);
}

/* 読み残しのある相手が閉じた (接続が壊れる) 側の記録と、その後の呼び出し。 */
static void aborted(void) {
    SOCKET listener = tcp();
    SOCKET client = tcp();
    SOCKET served;
    HANDLE event = WSACreateEvent();
    Internet name = bound(listener);
    listen(listener, 5);
    connect(client, &name, sizeof name);
    served = accept(listener, 0, 0);
    Sleep(100);
    WSASetLastError(MARK);
    asked("select", (DWORD)WSAEventSelect(client, event, FD_READ | FD_CLOSE));
    asked("unread", (DWORD)send(client, "left", 4, 0));
    Sleep(100);
    asked("abort", (DWORD)closesocket(served));
    waited("reset arrives", event, 5000);
    enumerated("reset", client, event);
    asked("recv reset", (DWORD)recv(client, buffer, 16, 0));
    enumerated("after reset", client, event);
    closesocket(client);
    closesocket(listener);
    WSACloseEvent(event);
}

/* 取り出さないうちに読み切った記録、受け付けた後の記録、選んでいない種類の記録が後の選択に残るか。 */
static void kept(void) {
    SOCKET listener = tcp();
    SOCKET client = tcp();
    SOCKET served;
    HANDLE event = WSACreateEvent();
    HANDLE accepting = WSACreateEvent();
    Internet name = bound(listener);
    listen(listener, 5);
    WSAEventSelect(listener, accepting, FD_ACCEPT);
    connect(client, &name, sizeof name);
    Sleep(100);
    WSASetLastError(MARK);
    served = accept(listener, 0, 0);
    asked("accept before enum", served != NOTHING);
    enumerated("taken connection", listener, 0);
    asked("select read only", (DWORD)WSAEventSelect(client, event, FD_READ));
    enumerated("read only", client, event);
    asked("then all", (DWORD)WSAEventSelect(client, event, ALL));
    enumerated("left for later", client, event);
    asked("send", (DWORD)send(served, "abc", 3, 0));
    waited("arrives", event, 5000);
    asked("drain before enum", (DWORD)recv(client, buffer, 64, 0));
    enumerated("drained before enum", client, event);
    asked("send again", (DWORD)send(served, "abc", 3, 0));
    Sleep(100);
    asked("peek before enum", (DWORD)recv(client, buffer, 1, 2));
    enumerated("peeked", client, event);
    closesocket(served);
    closesocket(client);
    closesocket(listener);
    WSACloseEvent(event);
    WSACloseEvent(accepting);
}

static void refused(void) {
    SOCKET holder = tcp();
    SOCKET client = tcp();
    HANDLE event = WSACreateEvent();
    Internet name = bound(holder);
    WSASetLastError(MARK);
    asked("select refused", (DWORD)WSAEventSelect(client, event, ALL));
    asked("connect refused", (DWORD)connect(client, &name, sizeof name));
    enumerated("refused early", client, 0);
    waited("refusal", event, 10000);
    enumerated("refused", client, event);
    enumerated("refused once", client, event);
    closesocket(client);
    closesocket(holder);
    WSACloseEvent(event);
}

static void datagrams(void) {
    SOCKET s = udp();
    HANDLE event = WSACreateEvent();
    Internet name = bound(s);
    WSASetLastError(MARK);
    asked("select udp", (DWORD)WSAEventSelect(s, event, ALL));
    waited("udp writable", event, 5000);
    enumerated("udp first", s, event);
    asked("udp send", (DWORD)sendto(s, "one", 3, 0, &name, sizeof name));
    waited("udp data", event, 5000);
    enumerated("udp read", s, event);
    asked("udp send more", (DWORD)sendto(s, "two", 3, 0, &name, sizeof name));
    Sleep(100);
    enumerated("udp no new", s, event);
    asked("udp take", (DWORD)recvfrom(s, buffer, 64, 0, 0, 0));
    waited("udp left", event, 5000);
    enumerated("udp read left", s, event);
    asked("udp take rest", (DWORD)recvfrom(s, buffer, 64, 0, 0, 0));
    enumerated("udp empty", s, event);
    asked("udp take none", (DWORD)recvfrom(s, buffer, 64, 0, 0, 0));
    WSACloseEvent(event);
    asked("udp send unheard", (DWORD)sendto(s, "three", 5, 0, &name, sizeof name));
    Sleep(100);
    enumerated("udp closed event", s, 0);
    closesocket(s);
}

void entry(void) {
    static WSADATA data;
    Network found;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    WSASetLastError(MARK);
    asked("before select", (DWORD)WSAEventSelect(1, 0, 0));
    asked("before enum", (DWORD)WSAEnumNetworkEvents(1, 0, &found));
    WSAStartup(0x202, &data);
    WSASetLastError(MARK);
    refusals();
    streams();
    refused();
    datagrams();
    joined();
    again();
    aborted();
    kept();
    WSACleanup();
    ExitProcess(42);
}
