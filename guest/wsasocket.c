/*
 * ws2_32 の WSASocketA・WSASocketW。家族・種類・手順の組と旗・群・WSAPROTOCOL_INFO ごとに、作れたかとエラー、作れたものの種類と
 * ハンドルの継承の旗を書く。受け付けたソケットの継承の旗も書く。生のソケットになる組合せは管理者の権利で答えが変わるので、
 * AF_UNIX はホストの機能なので呼ばない。
 */
#include "out.h"
#include "sock.h"

#define INVALID_SOCKET ((SOCKET)-1)
#define MARK 1234

IMPORT int WINAPI WSAStartup(unsigned short version, void *data);
IMPORT int WINAPI WSACleanup(void);
IMPORT int WINAPI WSAGetLastError(void);
IMPORT void WINAPI WSASetLastError(int error);
IMPORT SOCKET WINAPI WSASocketA(int family, int kind, int protocol, const void *info, unsigned group, DWORD flags);
IMPORT SOCKET WINAPI WSASocketW(int family, int kind, int protocol, const void *info, unsigned group, DWORD flags);
IMPORT int WINAPI closesocket(SOCKET socket);
IMPORT int WINAPI GetHandleInformation(HANDLE handle, DWORD *flags);
IMPORT int WINAPI SetHandleInformation(HANDLE handle, DWORD mask, DWORD flags);
IMPORT int WINAPI bind(SOCKET socket, const void *name, int length);
IMPORT int WINAPI listen(SOCKET socket, int backlog);
IMPORT int WINAPI getsockname(SOCKET socket, void *name, int *length);
IMPORT int WINAPI connect(SOCKET socket, const void *name, int length);
IMPORT SOCKET WINAPI accept(SOCKET socket, void *name, int *length);

static void made(SOCKET socket) {
    int error = WSAGetLastError();
    int kind = 0;
    int length = 0;
    DWORD flags = 0xffffffffu;
    line("  valid", socket != INVALID_SOCKET);
    line("  error", (DWORD)error);
    if (socket != INVALID_SOCKET) {
        if (ask_option(socket, 0xffff, 0x1008, &kind, sizeof kind, &length) == 0) {
            line("  type", (DWORD)kind);
        }
        GetHandleInformation((HANDLE)socket, &flags);
        line("  handle", flags);
        closesocket(socket);
    }
    WSASetLastError(MARK);
}

/* 待ち受けの旗 `flags` ごとの、受け付けたソケットのハンドルの継承の旗。`clear` は受け付ける前に継承の旗を消す。 */
static void accepted(DWORD flags, int clear) {
    /* AF_INET、port 0、127.0.0.1。 */
    unsigned char name[16] = {2, 0, 0, 0, 127, 0, 0, 1};
    int length = sizeof name;
    SOCKET listener = WSASocketW(2, 1, 6, 0, 0, flags);
    SOCKET client = WSASocketW(2, 1, 6, 0, 0, 0x81);
    SOCKET made_socket;
    DWORD handle = 0xffffffffu;
    put("accept");
    put(" flags ");
    put_hex(flags);
    put(" clear ");
    put_hex((DWORD)clear);
    put("\r\n");
    if (clear) {
        SetHandleInformation((HANDLE)listener, 1, 0);
    }
    line("  bound", bind(listener, name, sizeof name) == 0 && listen(listener, 1) == 0);
    line("  named", getsockname(listener, name, &length) == 0);
    line("  connected", connect(client, name, sizeof name) == 0);
    made_socket = accept(listener, 0, 0);
    GetHandleInformation((HANDLE)made_socket, &handle);
    line("  handle", handle);
    closesocket(made_socket);
    closesocket(client);
    closesocket(listener);
    WSASetLastError(MARK);
}

static void put_number(const char *label, DWORD value) {
    put(label);
    put(" ");
    put_hex(value);
}

static void wide(int family, int kind, int protocol, const void *info, unsigned group, DWORD flags) {
    put_number("w", (DWORD)family);
    put_number("", (DWORD)kind);
    put_number("", (DWORD)protocol);
    put_number(" info", info != 0);
    put_number(" group", group);
    put_number(" flags", flags);
    put("\r\n");
    WSASetLastError(MARK);
    made(WSASocketW(family, kind, protocol, info, group, flags));
}

void entry(void) {
    static unsigned char data[408];
    static int info[157];
    static const int shapes[][3] = {
        {2, 1, 0},  {2, 1, 6},   {2, 2, 0},  {2, 2, 17}, {23, 1, 6},  {23, 2, 17}, {0, 0, 0},  {0, 1, 0},  {0, 1, 6},  {0, 2, 17},
        {0, 0, 6},  {0, 0, 17},  {2, 0, 0},  {2, 0, 6},  {2, 0, 17},  {2, 1, 17},  {2, 2, 6},  {2, 1, 99}, {2, 2, 99}, {2, 4, 0},
        {2, 5, 0},  {2, 99, 0},  {2, -1, 0}, {-1, 1, 6}, {99, 1, 0},  {99, 99, 99}, {2, 1, -1}, {-1, -1, -1}};
    static const DWORD flags[] = {0, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x81, 0x100, 0x101, 0x200, 0x80000000u, 0xffffffffu};
    unsigned i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    WSASetLastError(MARK);
    wide(2, 1, 6, 0, 0, 0);
    WSAStartup(0x202, data);
    for (i = 0; i < sizeof shapes / sizeof shapes[0]; i++) {
        wide(shapes[i][0], shapes[i][1], shapes[i][2], 0, 0, 1);
    }
    for (i = 0; i < sizeof flags / sizeof flags[0]; i++) {
        wide(2, 1, 6, 0, 0, flags[i]);
        wide(2, 2, 17, 0, 0, flags[i]);
    }
    wide(99, 1, 0, 0, 0, 0xffffffffu);
    wide(2, 1, 6, 0, 1, 1);
    wide(2, 1, 6, 0, 2, 1);
    wide(2, 1, 6, 0, 3, 1);
    wide(2, 1, 6, 0, 0xffffffffu, 1);
    wide(2, 1, 6, info, 0, 1);
    wide(-1, -1, -1, info, 0, 1);
    info[19] = 2;
    info[22] = 1;
    info[23] = 6;
    wide(-1, -1, -1, info, 0, 1);
    wide(0, 0, 0, info, 0, 1);
    wide(2, 2, 17, info, 0, 1);
    put("a\r\n");
    WSASetLastError(MARK);
    made(WSASocketA(2, 1, 6, 0, 0, 1));
    made(WSASocketA(2, 2, 0, 0, 0, 0));
    made(WSASocketA(99, 1, 0, 0, 0, 0));
    accepted(1, 0);
    accepted(0x81, 0);
    accepted(1, 1);
    WSACleanup();
    wide(2, 1, 6, 0, 0, 0);
    ExitProcess(42);
}
