/*
 * プロセスのハンドルを渡すメモリの関数の縦断シナリオ (kernel32 の VirtualAllocEx・VirtualFreeEx・VirtualProtectEx・VirtualQueryEx・
 * ReadProcessMemory・WriteProcessMemory・VirtualLock・VirtualUnlock)。
 *
 * - ハンドル: 擬似ハンドル・開いた本物 (権限ごと)・別の種類・NULL。
 * - 読み書き: 続いたページ、途中で終わるページ、読むだけのページ・実行のページ・触れないページへの書き、長さ 0、読めた数の番地が NULL。
 * - 留める: 予約だけの範囲、触れないページ、長さ 0、二度、留めていないものを外す。
 *
 * 番地は確保した先頭からの差で書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef struct {
    DWORD base;
    DWORD allocation;
    DWORD first_protection;
    DWORD size;
    DWORD state;
    DWORD protection;
    DWORD kind;
} PAGES;

IMPORT LPVOID WINAPI VirtualAllocEx(HANDLE process, LPVOID at, DWORD size, DWORD kind, DWORD protection);
IMPORT BOOL WINAPI VirtualFreeEx(HANDLE process, LPVOID at, DWORD size, DWORD kind);
IMPORT BOOL WINAPI VirtualProtectEx(HANDLE process, LPVOID at, DWORD size, DWORD protection, DWORD *old);
IMPORT DWORD WINAPI VirtualQueryEx(HANDLE process, const void *at, PAGES *pages, DWORD size);
IMPORT BOOL WINAPI ReadProcessMemory(HANDLE process, const void *from, void *to, DWORD size, DWORD *done);
IMPORT BOOL WINAPI WriteProcessMemory(HANDLE process, void *to, const void *from, DWORD size, DWORD *done);
IMPORT BOOL WINAPI VirtualLock(LPVOID at, DWORD size);
IMPORT BOOL WINAPI VirtualUnlock(LPVOID at, DWORD size);
IMPORT BOOL WINAPI VirtualProtect(LPVOID at, DWORD size, DWORD protection, DWORD *old);
IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD id);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL signaled, LPCSTR name);

#define MARK 1234u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

/* 値と最後のエラー。 */
static void answer(const char *label, DWORD result) {
    DWORD error = GetLastError();
    put_value(label, result);
    put_value(" error", error);
}

#define SELF ((HANDLE)0xFFFFFFFFu)
#define PAGE 0x1000u

static char *room;
static char buffer[4 * PAGE];

static void at_room(const char *label, const void *address) {
    put_value(label, address == NULL ? 0xFFFFFFFFu : (DWORD)((const char *)address - room));
}

static void every(HANDLE process) {
    PAGES pages;
    DWORD old = 0xCDCDCDCDu;
    DWORD done = 0xCDCDCDCDu;
    char value = 'v';
    char *made;
    SetLastError(MARK);
    made = VirtualAllocEx(process, room, PAGE, 0x1000u, 4);
    answer(" alloc", made != NULL);
    SetLastError(MARK);
    answer(" query", VirtualQueryEx(process, room, &pages, sizeof pages));
    SetLastError(MARK);
    answer(" protect", (DWORD)VirtualProtectEx(process, room, 1, 4, &old));
    put_value(" old", old);
    SetLastError(MARK);
    answer(" write", (DWORD)WriteProcessMemory(process, room, &value, 1, &done));
    put_value(" done", done);
    done = 0xCDCDCDCDu;
    SetLastError(MARK);
    answer(" read", (DWORD)ReadProcessMemory(process, room, &value, 1, &done));
    put_value(" done", done);
    SetLastError(MARK);
    answer(" free", (DWORD)VirtualFreeEx(process, room, PAGE, 0x4000u));
    put("\r\n");
}

static void copy(BOOL write, DWORD at, DWORD size, BOOL counted) {
    DWORD done = 0xCDCDCDCDu;
    DWORD i;
    DWORD changed = 0;
    DWORD result;
    DWORD error;
    for (i = 0; i < sizeof buffer; i++) {
        buffer[i] = write ? 'w' : '~';
    }
    put(write ? "write" : "read");
    put_value(" at", at);
    put_value(" size", size);
    SetLastError(MARK);
    result = (DWORD)(write ? WriteProcessMemory(SELF, room + at, buffer, size, counted ? &done : NULL) : ReadProcessMemory(SELF, room + at, buffer, size, counted ? &done : NULL));
    error = GetLastError();
    put_value(" result", result);
    put_value(" error", error);
    put_value(" done", done);
    if (!write) {
        for (i = 0; i < sizeof buffer; i++) {
            changed += buffer[i] != '~';
        }
        put_value(" changed", changed);
    }
    put("\r\n");
}

static void protections(void) {
    static const DWORD PROTECTIONS[] = {1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x104, 0x102};
    DWORD i;
    DWORD old;
    PAGES pages;
    for (i = 0; i < sizeof PROTECTIONS / sizeof PROTECTIONS[0]; i++) {
        DWORD k;
        for (k = 0; k < 2; k++) {
            put_value("page protection", PROTECTIONS[i]);
            SetLastError(MARK);
            answer(" set", (DWORD)VirtualProtect(room + PAGE, PAGE, PROTECTIONS[i], &old));
            put(" ");
            copy(k == 1, PAGE - 4, 8, TRUE);
            VirtualQueryEx(SELF, room + PAGE, &pages, sizeof pages);
            put_value("page after", pages.protection);
            put("\r\n");
        }
    }
    VirtualProtect(room + PAGE, PAGE, 4, &old);
}

static void lock(const char *name, BOOL unlock, DWORD at, DWORD size) {
    put(name);
    put_value(" at", at);
    put_value(" size", size);
    SetLastError(MARK);
    answer(" result", (DWORD)(unlock ? VirtualUnlock(room + at, size) : VirtualLock(room + at, size)));
    put("\r\n");
}

void entry(void) {
    static const DWORD ACCESS[] = {0x1F0FFF, 0x8, 0x10, 0x20, 0x28, 0x18, 0x38, 0x400, 0x1000, 0x408, 0};
    DWORD i;
    DWORD old;
    PAGES pages;
    HANDLE event;
    char *more;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("othermem: start\r\n");
    /* 4 ページを確保し、その後に予約だけの 4 ページを残す。 */
    room = VirtualAlloc(NULL, 8 * PAGE, 0x2000u, 4);
    VirtualAlloc(room, 4 * PAGE, 0x1000u, 4);
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    put("handle self");
    every(SELF);
    put("handle null");
    every(NULL);
    put("handle event");
    every(event);
    for (i = 0; i < sizeof ACCESS / sizeof ACCESS[0]; i++) {
        HANDLE process = OpenProcess(ACCESS[i], FALSE, GetCurrentProcessId());
        put_value("handle access", ACCESS[i]);
        put_value(" opened", process != NULL);
        every(process);
        CloseHandle(process);
    }
    VirtualAlloc(room, 4 * PAGE, 0x1000u, 4);
    copy(FALSE, 0, 0, TRUE);
    copy(FALSE, 0, 16, TRUE);
    copy(FALSE, 0, 16, FALSE);
    copy(FALSE, PAGE - 8, 2 * PAGE, TRUE);
    copy(FALSE, 3 * PAGE, 2 * PAGE, TRUE);
    copy(FALSE, 4 * PAGE - 8, 16, TRUE);
    copy(FALSE, 4 * PAGE, 16, TRUE);
    copy(FALSE, 4 * PAGE, 0, TRUE);
    copy(TRUE, 0, 0, TRUE);
    copy(TRUE, 0, 16, TRUE);
    copy(TRUE, 0, 16, FALSE);
    copy(TRUE, PAGE - 8, 2 * PAGE, TRUE);
    copy(TRUE, 3 * PAGE, 2 * PAGE, TRUE);
    copy(TRUE, 4 * PAGE - 8, 16, TRUE);
    copy(TRUE, 4 * PAGE, 16, TRUE);
    copy(TRUE, 4 * PAGE, 0, TRUE);
    protections();
    SetLastError(MARK);
    answer("both unreadable", (DWORD)ReadProcessMemory(SELF, room + 5 * PAGE, room + 6 * PAGE, 4, &old));
    put_value(" done", old);
    SetLastError(MARK);
    answer(" to_unwritable", (DWORD)ReadProcessMemory(SELF, room, room + 4 * PAGE - 4, 8, &old));
    put_value(" done", old);
    SetLastError(MARK);
    answer(" kernel", (DWORD)ReadProcessMemory(SELF, (void *)0xFFFF0000u, buffer, 4, &old));
    put_value(" done", old);
    SetLastError(MARK);
    answer(" wraps", (DWORD)ReadProcessMemory(SELF, room, buffer, 0xFFFFFFF0u, &old));
    put_value(" done", old);
    SetLastError(MARK);
    answer(" null", (DWORD)ReadProcessMemory(SELF, NULL, buffer, 4, &old));
    put_value(" done", old);
    put("\r\n");
    more = VirtualAllocEx(SELF, room + 5 * PAGE + 1, 2, 0x1000u, 2);
    at_room("alloc committed", more);
    SetLastError(MARK);
    answer(" query", VirtualQueryEx(SELF, room + 5 * PAGE, &pages, sizeof pages));
    put_value(" base", pages.base - (DWORD)room);
    put_value(" size", pages.size);
    put_value(" protection", pages.protection);
    SetLastError(MARK);
    answer(" query_small", VirtualQueryEx(SELF, room, &pages, 27));
    SetLastError(MARK);
    answer(" bad_kind", (DWORD)VirtualAllocEx(SELF, NULL, 1, 0, 4));
    SetLastError(MARK);
    answer(" zero_size", (DWORD)VirtualAllocEx(SELF, NULL, 0, 0x3000u, 4));
    SetLastError(MARK);
    answer(" low", (DWORD)VirtualAllocEx(SELF, (LPVOID)1, 1, 0x3000u, 4));
    SetLastError(MARK);
    answer(" free_kind", (DWORD)VirtualFreeEx(SELF, room, 0, 0x1000u));
    SetLastError(MARK);
    answer(" free_sized_release", (DWORD)VirtualFreeEx(SELF, room, PAGE, 0x8000u));
    put("\r\n");
    lock("lock", FALSE, 0, 1);
    lock("lock", FALSE, 0, 1);
    lock("unlock", TRUE, 0, 1);
    lock("unlock", TRUE, 0, 1);
    lock("unlock", TRUE, PAGE, 1);
    lock("lock", FALSE, PAGE - 1, 2);
    lock("unlock", TRUE, 0, 3 * PAGE);
    lock("unlock", TRUE, 0, 2 * PAGE);
    lock("lock", FALSE, 0, 0);
    lock("unlock", TRUE, 0, 0);
    lock("lock", FALSE, 3 * PAGE, 2 * PAGE);
    lock("unlock", TRUE, 3 * PAGE, 1);
    lock("lock", FALSE, 6 * PAGE, 1);
    lock("unlock", TRUE, 6 * PAGE, 1);
    VirtualProtect(room + PAGE, PAGE, 1, &old);
    lock("lock_noaccess", FALSE, PAGE, 1);
    VirtualProtect(room + PAGE, PAGE, 0x104, &old);
    lock("lock_guard", FALSE, PAGE, 1);
    lock("lock_guard", FALSE, PAGE, 1);
    lock("unlock", TRUE, PAGE, 1);
    VirtualFree(room, 0, 0x8000u);
    put("othermem: end\r\n");
    ExitProcess(42);
}
