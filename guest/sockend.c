/*
 * ソケットの終わり方の縦断シナリオ (ws2_32 の closesocket・WSACleanup と kernel32 の CloseHandle)。体験版 35b2。
 *
 * - CloseHandle でソケットを閉じ、続けて closesocket。
 * - closesocket にイベントのハンドルと 0。イベントはその後も使えるか。
 * - 開いたソケットを残した WSACleanup の後の CloseHandle と、もう一度 WSAStartup した後の closesocket。
 * - ハンドルの番号の下位 2 ビットを立てた closesocket。
 * - 閉じた番号・イベント・0 への setsockopt・ioctlsocket。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef DWORD SOCKET;

IMPORT int WINAPI WSAStartup(unsigned short version, void *data);
IMPORT int WINAPI WSACleanup(void);
IMPORT SOCKET WINAPI socket(int family, int kind, int protocol);
IMPORT int WINAPI closesocket(SOCKET socket);
IMPORT int WINAPI ioctlsocket(SOCKET socket, long command, DWORD *argument);
IMPORT int WINAPI setsockopt(SOCKET socket, int level, int option, const void *value, int length);
IMPORT int WINAPI getsockopt(SOCKET socket, int level, int option, void *value, int *length);

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(1234u);
}

static void options(const char *name, SOCKET made) {
    DWORD on = 1, got = 0xCCCCCCCCu;
    int length = 4;
    put(name);
    put(":\r\n");
    SetLastError(1234u);
    result("  set", (DWORD)setsockopt(made, 6, 1, &on, 4));
    result("  get", (DWORD)getsockopt(made, 6, 1, &got, &length));
    line("  value", got);
    line("  length", (DWORD)length);
    SetLastError(1234u);
    result("  ioctl", (DWORD)ioctlsocket(made, (long)0x8004667Eu, &on));
}

static void values(void) {
    SOCKET made = socket(2, 1, 0);
    DWORD on = 0x100, got, zero = 0;
    int length;
    SetLastError(1234u);
    result("nodelay.set_256", (DWORD)setsockopt(made, 6, 1, &on, 4));
    got = 0xCCCCCCCCu;
    length = 4;
    result("nodelay.get", (DWORD)getsockopt(made, 6, 1, &got, &length));
    line("  value", got);
    SetLastError(1234u);
    result("nodelay.set_zero", (DWORD)setsockopt(made, 6, 1, &zero, 4));
    got = 0xCCCCCCCCu;
    length = 1;
    result("nodelay.get_one", (DWORD)getsockopt(made, 6, 1, &got, &length));
    line("  value", got);
    line("  length", (DWORD)length);
    on = 1;
    SetLastError(1234u);
    result("nodelay.set_short", (DWORD)setsockopt(made, 6, 1, &on, 1));
    result("nodelay.set_none", (DWORD)setsockopt(made, 6, 1, &on, 0));
    result("nodelay.set_null", (DWORD)setsockopt(made, 6, 1, NULL, 4));
    length = 0;
    result("nodelay.get_none", (DWORD)getsockopt(made, 6, 1, &got, &length));
    line("  length", (DWORD)length);
    length = 3;
    SetLastError(1234u);
    result("type.get_short", (DWORD)getsockopt(made, 0xFFFF, 0x1008, &got, &length));
    line("  length", (DWORD)length);
    length = 8;
    SetLastError(1234u);
    result("type.get_long", (DWORD)getsockopt(made, 0xFFFF, 0x1008, &got, &length));
    line("  length", (DWORD)length);
    SetLastError(1234u);
    result("values.close", (DWORD)closesocket(made));
    made = socket(2, 2, 0);
    options("udp", made);
    length = 4;
    result("udp.type", (DWORD)getsockopt(made, 0xFFFF, 0x1008, &got, &length));
    line("  value", got);
    closesocket(made);
}

void entry(void) {
    static unsigned char data[512];
    SOCKET made;
    HANDLE event;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sockend: start\r\n");
    line("startup", (DWORD)WSAStartup(0x0202, data));
    made = socket(2, 1, 0);
    SetLastError(1234u);
    result("handle.close", (DWORD)CloseHandle((HANDLE)made));
    result("handle.closesocket", (DWORD)closesocket(made));
    options("closed", made);
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    SetLastError(1234u);
    result("event.closesocket", (DWORD)closesocket((SOCKET)event));
    options("event", (SOCKET)event);
    result("event.set", (DWORD)SetEvent(event));
    CloseHandle(event);
    SetLastError(1234u);
    result("zero.closesocket", (DWORD)closesocket(0));
    options("zero", 0);
    made = socket(2, 1, 0);
    SetLastError(1234u);
    result("low_bits.closesocket", (DWORD)closesocket(made | 1u));
    result("low_bits.after", (DWORD)closesocket(made));
    values();
    made = socket(2, 1, 0);
    SetLastError(1234u);
    result("open.cleanup", (DWORD)WSACleanup());
    result("open.closesocket_stopped", (DWORD)closesocket(made));
    result("open.restart", (DWORD)WSAStartup(0x0202, data));
    result("open.closesocket_again", (DWORD)closesocket(made));
    result("open.handle", (DWORD)CloseHandle((HANDLE)made));
    line("cleanup", (DWORD)WSACleanup());
    put("sockend: end\r\n");
    ExitProcess(42);
}
