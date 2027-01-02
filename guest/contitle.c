/*
 * コンソールの題名 (SetConsoleTitleA・W、GetConsoleTitleA・W)、サイクル数 (QueryThreadCycleTime・
 * QueryProcessCycleTime)、時刻の調整 (GetSystemTimeAdjustment)。
 *
 * 一行は `名前.番号=答え error=最後のエラー (前に 1234)` と書かれた値。
 */
#include "out.h"

typedef unsigned short WCHAR16;

IMPORT BOOL WINAPI SetConsoleCP(DWORD page);
IMPORT BOOL WINAPI SetConsoleOutputCP(DWORD page);
IMPORT BOOL WINAPI SetConsoleTitleW(const WCHAR16 *title);
IMPORT BOOL WINAPI SetConsoleTitleA(const char *title);
IMPORT DWORD WINAPI GetConsoleTitleW(WCHAR16 *title, DWORD size);
IMPORT DWORD WINAPI GetConsoleTitleA(char *title, DWORD size);
IMPORT BOOL WINAPI QueryThreadCycleTime(HANDLE thread, unsigned long long *cycles);
IMPORT BOOL WINAPI QueryProcessCycleTime(HANDLE process, unsigned long long *cycles);
IMPORT BOOL WINAPI GetSystemTimeAdjustment(DWORD *adjustment, DWORD *increment, BOOL *disabled);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD id);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT DWORD WINAPI GetModuleFileNameW(HANDLE module, WCHAR16 *name, DWORD size);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);

#define MARK 1234u
#define ROOM 128

static WCHAR16 wide[ROOM];
static char narrow[ROOM];

static void head(const char *name, DWORD index, DWORD got, DWORD error) {
    put(name);
    put(".");
    put_hex(index);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
}

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void clear(void) {
    int i;
    for (i = 0; i < ROOM; i++) {
        wide[i] = 0xCCCC;
        narrow[i] = (char)0xCC;
    }
}

static void character(DWORD value) {
    char text[6];
    int i;
    if (value >= 0x20 && value < 0x7F) {
        text[0] = (char)value;
        text[1] = 0;
    } else {
        text[0] = '\\';
        for (i = 0; i < 4; i++) {
            text[1 + i] = "0123456789abcdef"[(value >> (12 - 4 * i)) & 15];
        }
        text[5] = 0;
    }
    put(text);
}

static void title_w(DWORD index, DWORD size, int null_buffer) {
    DWORD got, error;
    int i, end = ROOM;
    clear();
    SetLastError(MARK);
    got = GetConsoleTitleW(null_buffer ? NULL : wide, size);
    error = GetLastError();
    head("get.w", index, got, error);
    put(" [");
    while (end > 0 && wide[end - 1] == 0xCCCC) {
        end--;
    }
    for (i = 0; i < end; i++) {
        character(wide[i]);
    }
    put("]\r\n");
}

static void title_a(DWORD index, DWORD size, int null_buffer) {
    DWORD got, error;
    int i, end = ROOM;
    clear();
    SetLastError(MARK);
    got = GetConsoleTitleA(null_buffer ? NULL : narrow, size);
    error = GetLastError();
    head("get.a", index, got, error);
    put(" [");
    while (end > 0 && narrow[end - 1] == (char)0xCC) {
        end--;
    }
    for (i = 0; i < end; i++) {
        character((unsigned char)narrow[i]);
    }
    put("]\r\n");
}

static void set_w(DWORD index, const WCHAR16 *title) {
    BOOL got;
    DWORD error;
    SetLastError(MARK);
    got = SetConsoleTitleW(title);
    error = GetLastError();
    head("set.w", index, (DWORD)got, error);
    put("\r\n");
}

static void set_a(DWORD index, const char *title) {
    BOOL got;
    DWORD error;
    SetLastError(MARK);
    got = SetConsoleTitleA(title);
    error = GetLastError();
    head("set.a", index, (DWORD)got, error);
    put("\r\n");
}

static void titles(void) {
    static const DWORD sizes[] = {0u, 1u, 2u, 4u, 5u, 6u, 64u};
    static WCHAR16 long_title[70000];
    DWORD i, got, error;
    SetLastError(MARK);
    got = GetConsoleTitleW(wide, ROOM);
    error = GetLastError();
    head("first", 0, got != 0 ? 1u : 0u, error);
    put("\r\n");
    set_w(0, (const WCHAR16 *)u"title");
    for (i = 0; i < 7; i++) {
        title_w(i, sizes[i], 0);
        title_a(i, sizes[i], 0);
    }
    title_w(7, 0, 1);
    title_a(7, 0, 1);
    title_w(8, 64, 1);
    title_a(8, 64, 1);
    set_w(1, (const WCHAR16 *)u"");
    title_w(9, 64, 0);
    title_a(9, 64, 0);
    set_a(2, "narrow\x80\xe9");
    title_w(10, 64, 0);
    title_a(10, 64, 0);
    set_w(3, (const WCHAR16 *)u"\u3042\u20ac\u00e9");
    title_w(11, 64, 0);
    title_a(11, 64, 0);
    title_a(12, 3, 0);
    set_w(4, NULL);
    title_w(13, 64, 0);
    set_a(5, NULL);
    title_w(14, 64, 0);
    for (i = 0; i < 69999; i++) {
        long_title[i] = 'x';
    }
    long_title[69999] = 0;
    set_w(6, long_title);
    SetLastError(MARK);
    got = GetConsoleTitleW(wide, ROOM);
    error = GetLastError();
    head("long", 0, got, error);
    put("\r\n");
    long_title[65535] = 0;
    set_w(7, long_title);
    long_title[65534] = 0;
    set_w(8, long_title);
    set_w(9, (const WCHAR16 *)u"end");
}

static void cycle(const char *name, DWORD index, BOOL(WINAPI *query)(HANDLE, unsigned long long *), HANDLE handle) {
    unsigned long long cycles = 0x5555555555555555ull;
    BOOL got;
    DWORD error;
    SetLastError(MARK);
    got = query(handle, &cycles);
    error = GetLastError();
    head(name, index, (DWORD)got, error);
    field("written", cycles != 0x5555555555555555ull);
    field("nonzero", cycles != 0);
    put("\r\n");
}

static void cycles(void) {
    static const DWORD access[] = {0x200u, 0x400u, 0x1000u};
    unsigned long long before = 0, after = 0;
    volatile DWORD spin;
    DWORD i;
    cycle("thread", 0, QueryThreadCycleTime, GetCurrentThread());
    cycle("thread", 1, QueryThreadCycleTime, GetCurrentProcess());
    cycle("thread", 2, QueryThreadCycleTime, (HANDLE)0x1234);
    cycle("process", 0, QueryProcessCycleTime, GetCurrentProcess());
    cycle("process", 1, QueryProcessCycleTime, GetCurrentThread());
    cycle("process", 2, QueryProcessCycleTime, (HANDLE)0x1234);
    for (i = 0; i < 3; i++) {
        HANDLE process = OpenProcess(access[i], 0, GetCurrentProcessId());
        cycle("process", 10 + i, QueryProcessCycleTime, process);
        CloseHandle(process);
    }
    QueryThreadCycleTime(GetCurrentThread(), &before);
    for (spin = 0; spin < 2000000u; spin++) {
    }
    QueryThreadCycleTime(GetCurrentThread(), &after);
    head("spin", 0, after - before > 2000000u, 0);
    put("\r\n");
}

static void adjustment(void) {
    DWORD adjustment_ = 0, increment = 0;
    BOOL disabled = 77, got;
    DWORD error;
    SetLastError(MARK);
    got = GetSystemTimeAdjustment(&adjustment_, &increment, &disabled);
    error = GetLastError();
    head("adjustment", 0, (DWORD)got, error);
    field("near", adjustment_ + 1000u > increment && adjustment_ < increment + 1000u);
    field("increment", increment);
    field("disabled", (DWORD)disabled);
    put("\r\n");
}

/* A の関数が使うコードページ。入力と出力を違う番号にして、どちらで変換するかを見る。 */
static void pages(void) {
    static const DWORD pairs[][2] = {{437u, 1252u}, {1252u, 437u}, {932u, 65001u}, {65001u, 932u}};
    DWORD i;
    for (i = 0; i < 4; i++) {
        SetConsoleCP(pairs[i][0]);
        SetConsoleOutputCP(pairs[i][1]);
        set_a(30 + i, "p\x80\xe9\x82\xa0z");
        title_w(30 + i, 64, 0);
        title_a(30 + i, 64, 0);
        set_w(40 + i, (const WCHAR16 *)u"\u00e9\u20ac\u3042\u2592z");
        title_a(40 + i, 64, 0);
        title_a(50 + i, 4, 0);
        title_a(60 + i, 1, 0);
    }
    SetConsoleCP(437);
    SetConsoleOutputCP(437);
}

static void missing_outputs(void) {
    BOOL got;
    DWORD error;
    SetLastError(MARK);
    got = QueryThreadCycleTime(GetCurrentThread(), NULL);
    error = GetLastError();
    head("null", 0, (DWORD)got, error);
    put("\r\n");
    SetLastError(MARK);
    got = QueryProcessCycleTime(GetCurrentProcess(), NULL);
    error = GetLastError();
    head("null", 1, (DWORD)got, error);
    put("\r\n");
}

/* 新しいコンソールの題名と、コンソールの無いときの答え。sake に無い関数なので名前で引き、測るときだけ呼ぶ。 */
static void detached(void) {
    HANDLE kernel = GetModuleHandleA("kernel32.dll");
    BOOL(WINAPI * release)(void) = (BOOL(WINAPI *)(void))GetProcAddress(kernel, "FreeConsole");
    BOOL(WINAPI * allocate)(void) = (BOOL(WINAPI *)(void))GetProcAddress(kernel, "AllocConsole");
    static WCHAR16 module[260];
    DWORD got, length_, i, same = 1;
    if (release == NULL || allocate == NULL) {
        return;
    }
    release();
    title_w(20, 64, 0);
    title_a(20, 64, 0);
    set_w(20, (const WCHAR16 *)u"x");
    allocate();
    length_ = GetModuleFileNameW(NULL, module, 260);
    got = GetConsoleTitleW(wide, ROOM);
    for (i = 0; i < length_ && i < ROOM; i++) {
        same &= wide[i] == module[i];
    }
    head("fresh", 0, got == length_ ? 1u : got, 0);
    field("length", length_);
    field("same", same);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("contitle: start\r\n");
    titles();
    cycles();
    adjustment();
    pages();
    missing_outputs();
    detached();
    ExitProcess(42);
}
