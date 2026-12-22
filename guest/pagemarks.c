/*
 * ページごとの印の縦断シナリオ (実行だけの権限 PAGE_EXECUTE と、VirtualLock で留めたページと、WriteProcessMemory が
 * 実行のページの権限を書く間だけ変えること)。
 *
 * - 実行だけの権限: 確保・権限の変更・並びの境・見張りとの組・データとして読むことと走らせること。
 * - 書くまでの写しの権限: 自分だけのメモリには付かない。
 * - 書き込み: 実行のページから始まる範囲が、同じ並びの中・隣の並び・読むだけのページへ続くとき。見張りの受け取り先。権利の足りないハンドル。
 *   実行ファイルのコードのページ。
 * - 留める: 見張りを付けたページ、利用者の範囲の外、解放して取り直したページ、スタック。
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

/* `at` からの並び。 */
static void look(DWORD at) {
    PAGES pages;
    VirtualQueryEx(SELF, room + at, &pages, sizeof pages);
    put_value(" at", at);
    put_value(" first", pages.first_protection);
    put_value(" protection", pages.protection);
    put_value(" size", pages.size);
}

static void set(DWORD at, DWORD size, DWORD protection) {
    DWORD old = 0xCDCDCDCDu;
    put_value("set at", at);
    put_value(" size", size);
    put_value(" protection", protection);
    SetLastError(MARK);
    answer(" result", (DWORD)VirtualProtect(room + at, size, protection, &old));
    put_value(" old", old);
    look(at);
    put("\r\n");
}

static void made(DWORD protection) {
    char *at;
    put_value("alloc protection", protection);
    SetLastError(MARK);
    at = VirtualAlloc(NULL, 2 * PAGE, 0x3000u, protection);
    answer(" made", at != NULL);
    if (at != NULL) {
        room = at;
        look(0);
        VirtualFree(at, 0, 0x8000u);
    }
    SetLastError(MARK);
    at = VirtualAlloc(NULL, 2 * PAGE, 0x2000u, protection);
    answer(" reserved", at != NULL);
    if (at != NULL) {
        VirtualFree(at, 0, 0x8000u);
    }
    put("\r\n");
}

static void put_through(HANDLE process, const char *name, DWORD at, DWORD size) {
    DWORD done = 0xCDCDCDCDu;
    put(name);
    put_value(" at", at);
    put_value(" size", size);
    SetLastError(MARK);
    answer(" result", (DWORD)WriteProcessMemory(process, room + at, buffer, size, &done));
    put_value(" done", done);
    look(at);
    put("\r\n");
}

/* 三つのページの権限を決めてから、始めのページの終わりの 4 バイト前から書く。 */
static void across(DWORD first, DWORD second, DWORD third) {
    DWORD old;
    VirtualProtect(room, 3 * PAGE, 4, &old);
    VirtualProtect(room + 2 * PAGE, PAGE, third, &old);
    VirtualProtect(room + PAGE, PAGE, second, &old);
    VirtualProtect(room, PAGE, first, &old);
    put_value("across first", first);
    put_value(" second", second);
    put_value(" third", third);
    put(" ");
    put_through(SELF, "write", PAGE - 4, PAGE + 8);
    put("across after");
    look(PAGE);
    look(2 * PAGE);
    put("\r\n");
}

/* 重なる範囲の写しの向き: 短い写しと長い写し、重なりの幅ごと。 */
static void overlap(DWORD size, DWORD distance) {
    DWORD i;
    DWORD k;
    put_value("overlap size", size);
    put_value(" distance", distance);
    for (k = 0; k < 2; k++) {
        DWORD done = 0xCDCDCDCDu;
        DWORD sum = 0;
        for (i = 0; i < 2 * PAGE; i++) {
            room[i] = (char)(i ^ (i >> 8));
        }
        SetLastError(MARK);
        answer(k == 0 ? " up" : " down", (DWORD)ReadProcessMemory(SELF, room + (k == 0 ? 0 : distance), room + (k == 0 ? distance : 0), size, &done));
        for (i = 0; i < 2 * PAGE; i++) {
            sum = sum * 31 + (unsigned char)room[i];
        }
        put_value(" sum", sum);
    }
    put("\r\n");
}

static void lock(const char *name, BOOL unlock, char *at, DWORD size) {
    put(name);
    SetLastError(MARK);
    answer(" result", (DWORD)(unlock ? VirtualUnlock(at, size) : VirtualLock(at, size)));
    put("\r\n");
}

static __declspec(noinline) DWORD patched(void) {
    static volatile DWORD seed = 7;
    return seed + 1;
}

/* 診断。 */
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT DWORD WINAPI GetTimeZoneInformation(TIME_ZONE_INFORMATION *zone);
IMPORT DWORD WINAPI GetDynamicTimeZoneInformation(DWORD *out);
typedef BOOL(WINAPI *TOKEN)(HANDLE process, DWORD access, HANDLE *token);
typedef BOOL(WINAPI *LOOKUP)(LPCSTR system, LPCSTR name, DWORD *luid);
typedef BOOL(WINAPI *ADJUST)(HANDLE token, BOOL off, DWORD *now, DWORD size, DWORD *old, DWORD *length);
typedef BOOL(WINAPI *SETZONE)(const void *zone);
static void runs(DWORD size, DWORD distance) {
    DWORD i;
    DWORD again;
    for (again = 0; again < 3; again++) {
        DWORD last = 0xFFFFFFFFu;
        unsigned short *words = (unsigned short *)(void *)room;
        for (i = 0; i < PAGE; i++) {
            words[i] = (unsigned short)(i * 2);
        }
        ReadProcessMemory(SELF, room, room + distance, size, NULL);
        put_value("runs size", size);
        put_value(" distance", distance);
        for (i = distance / 2; i < (distance + size) / 2; i++) {
            DWORD lag = (i * 2 - words[i]) & 0xFFFF;
            if (lag != last) {
                put_value(" ", i * 2);
                put_value(":", words[i]);
                last = lag;
            }
        }
        put("\r\n");
    }
}
static void zoned(void) {
    static DWORD before[108];
    static DWORD plain[43];
    static DWORD after[108];
    HANDLE advapi = LoadLibraryA("advapi32.dll");
    HANDLE kernel = LoadLibraryA("kernel32.dll");
    HANDLE token = NULL;
    DWORD state[4];
    DWORD i;
    SETZONE set = (SETZONE)GetProcAddress(kernel, "SetTimeZoneInformation");
    SETZONE set_dynamic = (SETZONE)GetProcAddress(kernel, "SetDynamicTimeZoneInformation");
    if (!set || !set_dynamic) {
        return;
    }
    answer("token", (DWORD)((TOKEN)GetProcAddress(advapi, "OpenProcessToken"))(SELF, 0x28, &token));
    state[0] = 1;
    answer(" lookup", (DWORD)((LOOKUP)GetProcAddress(advapi, "LookupPrivilegeValueA"))(NULL, "SeTimeZonePrivilege", state + 1));
    state[3] = 2;
    SetLastError(0);
    answer(" adjust", (DWORD)((ADJUST)GetProcAddress(advapi, "AdjustTokenPrivileges"))(token, FALSE, state, 0, NULL, NULL));
    GetDynamicTimeZoneInformation(before);
    plain[0] = (DWORD)-15;
    SetLastError(MARK);
    answer(" set", (DWORD)set(plain));
    SetLastError(MARK);
    answer(" get", GetDynamicTimeZoneInformation(after));
    for (i = 0; i < 108; i++) {
        if (after[i] != 0) {
            put_value(" ", i);
            put_value("=", after[i]);
        }
    }
    answer(" restore", (DWORD)set_dynamic(before));
    put("\r\n");
}

void entry(void) {
    static const DWORD PROTECTIONS[] = {0x10, 0x110, 0x08, 0x80, 0x108, 0x180, 0x11, 0x30};
    static const DWORD ACCESS[] = {0x420, 0x1020, 0x28, 0x428, 0x38};
    static const unsigned char CODE[] = {0xB8, 0x2A, 0x00, 0x00, 0x00, 0xC3};
    DWORD i;
    DWORD old;
    DWORD done;
    PAGES pages;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("pagemarks: start\r\n");
    for (i = 0; i < sizeof PROTECTIONS / sizeof PROTECTIONS[0]; i++) {
        made(PROTECTIONS[i]);
    }
    room = VirtualAlloc(NULL, 8 * PAGE, 0x3000u, 4);
    for (i = 0; i < sizeof CODE; i++) {
        room[PAGE + i] = (char)CODE[i];
    }
    set(PAGE, PAGE, 0x10);
    put_value("execute reads", (unsigned char)room[PAGE + 1]);
    put_value(" runs", ((DWORD(*)(void))(room + PAGE))());
    put("\r\n");
    set(2 * PAGE, PAGE, 0x20);
    set(PAGE, 2 * PAGE, 0x10);
    set(3 * PAGE, PAGE, 0x20);
    set(2 * PAGE, PAGE, 0x110);
    set(2 * PAGE, PAGE, 0x20);
    set(0, 4 * PAGE, 4);
    VirtualFree(room + PAGE, PAGE, 0x4000u);
    put_value("commit again", VirtualAlloc(room + PAGE, PAGE, 0x1000u, 0x10) != NULL);
    look(PAGE);
    put_value(" over", VirtualAlloc(room, 2 * PAGE, 0x1000u, 0x20) != NULL);
    look(0);
    put("\r\n");
    set(0, 2 * PAGE, 4);
    for (i = 0; i < sizeof buffer; i++) {
        buffer[i] = 'w';
    }
    across(0x20, 0x20, 0x20);
    across(0x20, 0x20, 4);
    across(0x20, 0x10, 4);
    across(0x20, 2, 4);
    across(0x20, 4, 0x20);
    across(0x10, 0x10, 0x10);
    across(0x10, 0x20, 4);
    across(0x20, 0x40, 4);
    across(4, 0x40, 4);
    across(0x120, 0x20, 4);
    across(0x110, 4, 4);
    across(0x20, 0x104, 4);
    across(4, 0x104, 4);
    across(4, 4, 0x104);
    VirtualProtect(room, 3 * PAGE, 4, &old);
    {
        static const DWORD SIZES[] = {0x100, 0x1FF, 0x200, 0x201, 0x400, 0x1000};
        DWORD distance;
        for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
            for (distance = 0x40; distance <= 0x400; distance *= 4) {
                overlap(SIZES[i], distance);
            }
        }
    }
    for (i = 0; i < sizeof ACCESS / sizeof ACCESS[0]; i++) {
        HANDLE process = OpenProcess(ACCESS[i], FALSE, GetCurrentProcessId());
        put_value("rights", ACCESS[i]);
        put(" ");
        VirtualProtect(room, PAGE, 0x20, &old);
        put_through(process, "write", 0, 4);
        put_value("rights", ACCESS[i]);
        put(" ");
        VirtualProtect(room, PAGE, 4, &old);
        put_through(process, "write", 0, 4);
        put_value("rights", ACCESS[i]);
        put(" ");
        VirtualProtect(room, PAGE, 0x120, &old);
        put_through(process, "write", 0, 4);
        VirtualProtect(room, PAGE, 4, &old);
        CloseHandle(process);
    }
    /* 見張りの受け取り先へ読む。 */
    VirtualProtect(room + PAGE, PAGE, 0x104, &old);
    done = 0xCDCDCDCDu;
    SetLastError(MARK);
    answer("read to guard", (DWORD)ReadProcessMemory(SELF, room + 4 * PAGE, room + PAGE - 4, 8, &done));
    put_value(" done", done);
    look(PAGE);
    put("\r\n");
    /* 実行ファイルのコードを書き換える。 */
    put_value("code before", patched());
    done = 0xCDCDCDCDu;
    SetLastError(MARK);
    answer(" write", (DWORD)WriteProcessMemory(SELF, (void *)patched, CODE, sizeof CODE, &done));
    put_value(" done", done);
    put_value(" after", patched());
    VirtualQueryEx(SELF, (const void *)patched, &pages, sizeof pages);
    put_value(" protection", pages.protection);
    put("\r\n");
    /* 利用者の範囲の外。 */
    {
        static const DWORD OUTSIDE[] = {0, 0x7FFF0000u, 0x7FFF1000u, 0x80000000u, 0xFFFF0000u};
        for (i = 0; i < sizeof OUTSIDE / sizeof OUTSIDE[0]; i++) {
            put_value("outside at", OUTSIDE[i]);
            done = 0xCDCDCDCDu;
            SetLastError(MARK);
            answer(" write", (DWORD)WriteProcessMemory(SELF, (void *)OUTSIDE[i], buffer, 4, &done));
            put_value(" done", done);
            done = 0xCDCDCDCDu;
            SetLastError(MARK);
            answer(" read", (DWORD)ReadProcessMemory(SELF, room, (void *)OUTSIDE[i], 4, &done));
            put_value(" done", done);
            SetLastError(MARK);
            answer(" lock", (DWORD)VirtualLock((void *)OUTSIDE[i], 1));
            SetLastError(MARK);
            answer(" unlock", (DWORD)VirtualUnlock((void *)OUTSIDE[i], 1));
            put("\r\n");
        }
    }
    lock("lock", FALSE, room, 2 * PAGE);
    VirtualProtect(room, PAGE, 0x104, &old);
    lock("unlock guarded", TRUE, room, 1);
    VirtualProtect(room, PAGE, 4, &old);
    lock("unlock unguarded", TRUE, room, 1);
    VirtualProtect(room + PAGE, PAGE, 0x20, &old);
    lock("unlock executable", TRUE, room + PAGE, 1);
    VirtualProtect(room + PAGE, PAGE, 2, &old);
    lock("lock read only", FALSE, room + PAGE, 1);
    lock("unlock read only", TRUE, room + PAGE, 1);
    lock("lock partly", FALSE, room + 7 * PAGE, 2 * PAGE);
    lock("unlock partly", TRUE, room + 7 * PAGE, 1);
    lock("lock stack", FALSE, (char *)&old, 4);
    lock("unlock stack", TRUE, (char *)&old, 4);
    lock("lock code", FALSE, (char *)patched, 4);
    lock("unlock code", TRUE, (char *)patched, 4);
    VirtualProtect(room, 8 * PAGE, 4, &old);
    runs(0x200, 0x40);
    runs(0x400, 0x40);
    runs(0x1000, 0x40);
    runs(0x1000, 0x20);
    runs(0x1000, 0x10);
    runs(0x1000, 0x80);
    runs(0x1000, 0xC0);
    zoned();
    VirtualFree(room, 0, 0x8000u);
    put("pagemarks: end\r\n");
    ExitProcess(42);
}
