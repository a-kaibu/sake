/*
 * ws2_32 のイベントの WSACreateEvent・WSASetEvent・WSAResetEvent・WSACloseEvent・WSAWaitForMultipleEvents。WSAStartup の前後と
 * 最後の WSACleanup の後、開いていないハンドルとイベントでないハンドル、数と並びの誤りの答えと最後のエラーを書く。
 */
#include "out.h"

typedef struct {
    unsigned short version;
    unsigned char rest[400];
} WSADATA;

IMPORT int WINAPI WSAStartup(unsigned short version, WSADATA *data);
IMPORT int WINAPI WSACleanup(void);
IMPORT void WINAPI WSASetLastError(int error);
IMPORT int WINAPI WSAGetLastError(void);
IMPORT HANDLE WINAPI WSACreateEvent(void);
IMPORT int WINAPI WSASetEvent(HANDLE event);
IMPORT int WINAPI WSAResetEvent(HANDLE event);
IMPORT int WINAPI WSACloseEvent(HANDLE event);
IMPORT DWORD WINAPI WSAWaitForMultipleEvents(DWORD count, const HANDLE *events, int all, DWORD millis, int alertable);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD millis);
IMPORT HANDLE WINAPI CreateMutexW(void *security, int owned, const void *name);
IMPORT int WINAPI CloseHandle(HANDLE handle);

#define MARK 1234

static void asked(const char *label, DWORD answer) {
    line(label, answer);
    line("  error", (DWORD)WSAGetLastError());
    WSASetLastError(MARK);
}

static void waited(const char *label, DWORD count, const HANDLE *events, int all) {
    asked(label, WSAWaitForMultipleEvents(count, events, all, 0, 0));
}

static void made(const char *label, HANDLE *event) {
    *event = WSACreateEvent();
    line(label, *event != 0);
    line("  error", (DWORD)WSAGetLastError());
    WSASetLastError(MARK);
}

static void changes(HANDLE event) {
    waited("fresh", 1, &event, 0);
    asked("set", (DWORD)WSASetEvent(event));
    waited("signaled", 1, &event, 0);
    waited("stays", 1, &event, 0);
    asked("reset", (DWORD)WSAResetEvent(event));
    waited("lowered", 1, &event, 0);
    asked("kernel wait", WaitForSingleObject(event, 0));
}

static void several(HANDLE first, HANDLE second) {
    static HANDLE events[65];
    int i;
    events[0] = first;
    events[1] = second;
    WSASetEvent(second);
    WSASetLastError(MARK);
    waited("any", 2, events, 0);
    waited("all", 2, events, 1);
    WSASetEvent(first);
    WSASetLastError(MARK);
    waited("any both", 2, events, 0);
    waited("all both", 2, events, 1);
    for (i = 0; i < 65; i++) {
        events[i] = first;
    }
    waited("none", 0, events, 0);
    waited("too many", 65, events, 0);
    events[1] = (HANDLE)0x12345678;
    waited("unknown", 2, events, 0);
}

static void handles(void) {
    HANDLE closed = WSACreateEvent();
    HANDLE mutex = CreateMutexW(0, 0, 0);
    WSASetLastError(MARK);
    asked("close", (DWORD)WSACloseEvent(closed));
    asked("again", (DWORD)WSACloseEvent(closed));
    asked("set closed", (DWORD)WSASetEvent(closed));
    asked("reset closed", (DWORD)WSAResetEvent(closed));
    waited("wait closed", 1, &closed, 0);
    asked("set null", (DWORD)WSASetEvent(0));
    asked("reset null", (DWORD)WSAResetEvent(0));
    asked("close null", (DWORD)WSACloseEvent(0));
    asked("set mutex", (DWORD)WSASetEvent(mutex));
    asked("reset mutex", (DWORD)WSAResetEvent(mutex));
    asked("close mutex", (DWORD)WSACloseEvent(mutex));
}

void entry(void) {
    static WSADATA data;
    HANDLE first;
    HANDLE second;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    WSASetLastError(MARK);
    made("before", &first);
    asked("set before", (DWORD)WSASetEvent(first));
    waited("wait before", 1, &first, 0);
    asked("close before", (DWORD)WSACloseEvent(first));
    WSAStartup(0x202, &data);
    WSASetLastError(MARK);
    made("first", &first);
    made("second", &second);
    changes(first);
    several(first, second);
    handles();
    WSACleanup();
    WSASetLastError(MARK);
    asked("set after", (DWORD)WSASetEvent(first));
    waited("wait after", 1, &first, 0);
    ExitProcess(42);
}
