/*
 * ws2_32 の gethostname・GetHostNameW。名前は機械ごとに違うので、名前そのものは書かず、GetComputerNameExW (NetBIOS の名前) との
 * 大文字と小文字を区別しない一致と、入れ物の大きさの境の答えを書く。
 */
#include "out.h"

typedef unsigned short W;
typedef struct {
    unsigned short version;
    unsigned char rest[400];
} WSADATA;

IMPORT int WINAPI WSAStartup(unsigned short version, WSADATA *data);
IMPORT int WINAPI WSACleanup(void);
IMPORT void WINAPI WSASetLastError(int error);
IMPORT int WINAPI WSAGetLastError(void);
IMPORT int WINAPI gethostname(char *name, int length);
IMPORT int WINAPI GetHostNameW(W *name, int length);
IMPORT int WINAPI GetComputerNameExW(int format, W *name, DWORD *size);

#define MARK 1234

static void asked(const char *label, int answer) {
    line(label, (DWORD)answer);
    line("  error", (DWORD)WSAGetLastError());
    WSASetLastError(MARK);
}

static int folded(int unit) {
    return unit >= 'a' && unit <= 'z' ? unit - 32 : unit;
}

void entry(void) {
    static WSADATA data;
    static char name[300];
    static W wide[300];
    static W computer[300];
    DWORD size = 300;
    int length = 0;
    int same = 1;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    WSASetLastError(MARK);
    asked("before", gethostname(name, sizeof name));
    asked("wbefore", GetHostNameW(wide, 300));
    WSAStartup(0x202, &data);
    WSASetLastError(MARK);
    asked("plain", gethostname(name, sizeof name));
    asked("wide", GetHostNameW(wide, 300));
    while (name[length] != 0) {
        length++;
    }
    GetComputerNameExW(0, computer, &size);
    for (i = 0; i <= length; i++) {
        same &= wide[i] == (unsigned char)name[i];
    }
    line("wide same", (DWORD)same);
    for (same = 1, i = 0; i <= length && i < 15; i++) {
        same &= folded(name[i]) == folded(computer[i]);
    }
    line("computer", (DWORD)same);
    WSASetLastError(MARK);
    name[0] = '#';
    asked("exact", gethostname(name, length + 1));
    name[0] = '#';
    asked("short", gethostname(name, length));
    line("  kept", name[0] == '#');
    wide[0] = '#';
    asked("wshort", GetHostNameW(wide, length));
    line("  kept", wide[0] == '#');
    asked("zero", gethostname(name, 0));
    asked("negative", gethostname(name, -1));
    asked("null", gethostname(0, 64));
    asked("wnull", GetHostNameW(0, 64));
    WSACleanup();
    WSASetLastError(MARK);
    asked("after", gethostname(name, sizeof name));
    ExitProcess(42);
}
