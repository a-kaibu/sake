/*
 * ソケットの番地を決めて待ち受ける (ws2_32 の bind・listen・getsockname・closesocket)。自分の機械の中だけで、外とは話さない。
 *
 * 各行の終わりに `=返り値` と、WSAGetLastError (呼ぶ前に 1234 を置く) を書く。選ばれる port は毎回違うので、0 かどうかだけを書く。
 */
#include "row.h"

typedef __UINTPTR_TYPE__ SOCKET;
typedef void *HMODULE;
typedef unsigned short WORD;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT int WINAPI CloseHandle(void *handle);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);

typedef struct {
    WORD family;
    WORD port;
    unsigned char address[4];
    unsigned char zero[8];
} Internet;

typedef int(WINAPI *Startup)(WORD version, void *data);
typedef int(WINAPI *Cleanup)(void);
typedef int(WINAPI *Error)(void);
typedef void(WINAPI *SetError)(int error);
typedef SOCKET(WINAPI *Make)(int family, int kind, int protocol);
typedef int(WINAPI *Close)(SOCKET socket);
typedef int(WINAPI *Bind)(SOCKET socket, const void *address, int length);
typedef int(WINAPI *Listen)(SOCKET socket, int backlog);
typedef int(WINAPI *Name)(SOCKET socket, void *address, int *length);
typedef WORD(WINAPI *Order)(WORD value);

static Startup startup;
static Cleanup cleanup;
static Error last_error;
static SetError set_error;
static Make make;
static Close close_socket;
static Bind bind_to;
static Listen listen_on;
static Name sock_name;
static Order swap;


static void result(const char *label, int value) {
    int error = last_error();
    add_text(label);
    add('=');
    add_number((DWORD)value);
    if (error != (int)MARK) {
        add('!');
        add_number((DWORD)error);
    }
}

static Internet place(unsigned char a, unsigned char b, unsigned char c, unsigned char d, WORD port) {
    Internet made = {2, 0, {a, b, c, d}, {0}};
    made.port = swap(port);
    return made;
}

static void bound(const char *label, SOCKET made, const Internet *to, int length) {
    set_error(MARK);
    result(label, bind_to(made, to, length));
    finish();
}

static void listened(const char *label, SOCKET made, int backlog) {
    set_error(MARK);
    result(label, listen_on(made, backlog));
    finish();
}

static void named(const char *label, SOCKET made, int room, int no_name, int no_length) {
    static unsigned char out[64];
    for (DWORD at = 0; at < sizeof(out); at++) {
        out[at] = 0xCC;
    }
    int length = room;
    set_error(MARK);
    result(label, sock_name(made, no_name ? NULL : out, no_length ? NULL : &length));
    add_text(" length ");
    add_number((DWORD)length);
    if (out[0] != 0xCC) {
        const Internet *found = (const Internet *)out;
        add_text(" family ");
        add_number(found->family);
        add_text(" port ");
        add(found->port == 0 ? '0' : swap(found->port) >= 49152 ? 'h' : 'p');
        add_text(" address ");
        for (int at = 0; at < 4; at++) {
            add_number(found->address[at]);
            add('.');
        }
        DWORD zero = 1;
        for (int at = 0; at < 8; at++) {
            zero &= found->zero[at] == 0;
        }
        add_text(zero ? " zeros" : " filled");
        add_text(out[16] == 0xCC ? " kept" : " over");
    }
    finish();
}

static void closed(const char *label, SOCKET made) {
    set_error(MARK);
    result(label, close_socket(made));
    finish();
}

/*
 * CloseHandle で閉じた後の closesocket は一度だけ成功する。ただし後で作ったソケットが同じハンドルの値を使って閉じられた後なら
 * WSAENOTSOCK になる。値が使い回されるかは実行ごとに違うので、`reused` に合う答えなら同じ行にする。合わない答えは違いになる。
 */
static void closed_again(const char *label, SOCKET made, int reused) {
    int answer;
    int error;
    set_error(MARK);
    answer = close_socket(made);
    error = last_error();
    if (reused ? answer == -1 && error == 10038 : answer == 0 && (error == 0 || error == (int)MARK)) {
        add_text(label);
        add_text("=as-the-handle-says");
    } else {
        set_error((DWORD)error);
        result(label, answer);
    }
    finish();
}

static SOCKET opened(int family, int kind) {
    return make(family, kind, 0);
}

static void heading(const char *text) {
    add_text(text);
    finish();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HMODULE ws2 = LoadLibraryA("ws2_32.dll");
    startup = (Startup)GetProcAddress(ws2, "WSAStartup");
    cleanup = (Cleanup)GetProcAddress(ws2, "WSACleanup");
    last_error = (Error)GetProcAddress(ws2, "WSAGetLastError");
    set_error = (SetError)GetProcAddress(ws2, "WSASetLastError");
    make = (Make)GetProcAddress(ws2, "socket");
    close_socket = (Close)GetProcAddress(ws2, "closesocket");
    bind_to = (Bind)GetProcAddress(ws2, "bind");
    listen_on = (Listen)GetProcAddress(ws2, "listen");
    sock_name = (Name)GetProcAddress(ws2, "getsockname");
    swap = (Order)GetProcAddress(ws2, "htons");

    Internet here = place(127, 0, 0, 1, 0);
    heading("== before startup");
    bound("bind", 4, &here, 16);
    listened("listen", 4, 1);
    named("name", 4, 16, 0, 0);
    static unsigned char data[512];
    startup(0x0202, data);

    heading("== not a socket");
    bound("bind", 0x1234, &here, 16);
    listened("listen", 0x1234, 1);
    named("name", 0x1234, 16, 0, 0);

    heading("== arguments");
    SOCKET a = opened(2, 1);
    named("name unbound", a, 16, 0, 0);
    listened("listen unbound", a, 1);
    bound("null", a, NULL, 16);
    bound("length 15", a, &here, 15);
    bound("length 0", a, &here, 0);
    bound("length -1", a, &here, -1);
    Internet wrong = here;
    wrong.family = 23;
    bound("family 23", a, &wrong, 16);
    wrong.family = 0;
    bound("family 0", a, &wrong, 16);
    Internet away = place(8, 8, 8, 8, 0);
    bound("not mine", a, &away, 16);
    bound("loopback 2", a, &here, 128);
    bound("twice", a, &here, 16);
    named("name", a, 16, 0, 0);
    named("name long", a, 64, 0, 0);
    named("name short", a, 15, 0, 0);
    named("name zero", a, 0, 0, 0);
    named("name null", a, 16, 1, 0);
    named("name no length", a, 16, 0, 1);
    listened("listen", a, 1);
    listened("listen again", a, 5);
    listened("listen zero", a, 0);
    listened("listen negative", a, -1);
    listened("listen most", a, 0x7FFFFFFF);
    bound("bind listening", a, &here, 16);
    closed("close", a);
    closed("close again", a);
    named("name closed", a, 16, 0, 0);

    heading("== order");
    SOCKET o = opened(2, 1);
    bound("bound", o, &here, 16);
    bound("then not mine", o, &away, 16);
    wrong.family = 23;
    bound("then family", o, &wrong, 16);
    closed("close", o);
    o = opened(23, 1);
    bound("v6 socket v4 name", o, &here, 16);
    listened("v6 listen unbound", o, 1);
    closed("close", o);
    o = opened(2, 1);
    Internet bad = place(8, 8, 8, 8, 0);
    bad.family = 23;
    bound("family and address", o, &bad, 16);
    bound("short and family", o, &bad, 15);
    closed("close", o);

    heading("== shapes");
    SOCKET b = opened(2, 1);
    Internet any = place(0, 0, 0, 0, 0);
    bound("any", b, &any, 16);
    named("name", b, 16, 0, 0);
    closed("close", b);
    b = opened(2, 1);
    Internet other = place(127, 0, 0, 2, 0);
    bound("loopback other", b, &other, 16);
    named("name", b, 16, 0, 0);
    closed("close", b);
    b = opened(2, 1);
    Internet broadcast = place(255, 255, 255, 255, 0);
    bound("broadcast", b, &broadcast, 16);
    closed("close", b);
    b = opened(2, 1);
    Internet group = place(224, 0, 0, 1, 0);
    bound("group", b, &group, 16);
    closed("close", b);

    heading("== the same port");
    Internet one = place(127, 0, 0, 1, 47123);
    Internet all = place(0, 0, 0, 0, 47123);
    Internet two = place(127, 0, 0, 2, 47123);
    SOCKET first = opened(2, 1);
    SOCKET second = opened(2, 1);
    bound("first", first, &one, 16);
    bound("second same", second, &one, 16);
    bound("second any", second, &all, 16);
    bound("second other", second, &two, 16);
    SOCKET third = opened(2, 1);
    bound("third any", third, &all, 16);
    SOCKET udp = opened(2, 2);
    bound("udp same", udp, &one, 16);
    listened("listen udp", udp, 1);
    named("name udp", udp, 16, 0, 0);
    closed("close udp", udp);
    listened("listen first", first, 1);
    listened("listen second", second, 1);
    closed("close first", first);
    SOCKET fourth = opened(2, 1);
    bound("after close", fourth, &one, 16);
    closed("close fourth", fourth);
    closed("close second", second);
    closed("close third", third);

    heading("== any first");
    first = opened(2, 1);
    second = opened(2, 1);
    bound("first any", first, &all, 16);
    bound("second one", second, &one, 16);
    listened("listen first", first, 1);
    listened("listen second", second, 1);
    closed("close first", first);
    closed("close second", second);

    heading("== udp");
    first = opened(2, 2);
    bound("udp", first, &any, 16);
    named("name", first, 16, 0, 0);
    bound("twice", first, &any, 16);
    second = opened(2, 2);
    bound("udp port", second, &one, 16);
    third = opened(2, 2);
    bound("udp same port", third, &one, 16);
    closed("close", first);
    closed("close", second);
    closed("close", third);

    heading("== udp groups");
    first = opened(2, 2);
    Internet broadcast_udp = place(255, 255, 255, 255, 0);
    bound("broadcast", first, &broadcast_udp, 16);
    closed("close", first);
    first = opened(2, 2);
    bound("group", first, &group, 16);
    closed("close", first);
    first = opened(2, 2);
    bound("not mine", first, &away, 16);
    closed("close", first);

    heading("== closed by CloseHandle");
    first = opened(2, 1);
    bound("first", first, &one, 16);
    listened("listen", first, 1);
    add_text("handle=");
    add_number((DWORD)CloseHandle((void *)first));
    finish();
    second = opened(2, 1);
    bound("second same", second, &one, 16);
    closed("close second", second);
    closed_again("close first", first, second == first);
    third = opened(2, 1);
    bound("third same", third, &one, 16);
    closed("close third", third);

    cleanup();
    heading("== cleanup releases");
    startup(0x0202, data);
    first = opened(2, 1);
    bound("first", first, &one, 16);
    cleanup();
    startup(0x0202, data);
    second = opened(2, 1);
    bound("second same", second, &one, 16);
    closed("close second", second);

    cleanup();
    heading("== after cleanup");
    bound("bind", a, &here, 16);
    listened("listen", a, 1);
    named("name", a, 16, 0, 0);
    ExitProcess(42);
}
