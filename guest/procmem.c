/*
 * GetProcessMemoryInfo (psapi) と K32GetProcessMemoryInfo の縦断シナリオ。量は機械ごとに違うので、書くのは戻り値・
 * 最後のエラー・書かれた長さと、確保して触る前後の量の大小だけ。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef struct {
    DWORD cb;
    DWORD faults;
    SIZE_T peak_working;
    SIZE_T working;
    SIZE_T peak_paged;
    SIZE_T paged;
    SIZE_T peak_nonpaged;
    SIZE_T nonpaged;
    SIZE_T pagefile;
    SIZE_T peak_pagefile;
    SIZE_T private_usage;
    DWORD beyond[4];
} COUNTERS;

IMPORT BOOL WINAPI GetProcessMemoryInfo(HANDLE process, COUNTERS *counters, DWORD cb);
IMPORT BOOL WINAPI K32GetProcessMemoryInfo(HANDLE process, COUNTERS *counters, DWORD cb);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD id);
IMPORT DWORD WINAPI GetCurrentProcessId(void);

#define MARK 1234u
#define BLOCK (4u * 1024 * 1024)

static void fill(COUNTERS *counters, DWORD value) {
    DWORD *words = (DWORD *)counters;
    DWORD i;
    for (i = 0; i < sizeof(COUNTERS) / 4; i++) {
        words[i] = value;
    }
}

/* 呼び出し一回の戻り値・最後のエラーと、書かれた長さと、書かれた欄の終わり (埋めた値のままでない最後の語の次)。 */
static void shape(const char *name, HANDLE process, DWORD cb) {
    COUNTERS counters;
    DWORD *words = (DWORD *)&counters;
    DWORD written = 0;
    DWORD i;
    BOOL result;
    DWORD error;
    fill(&counters, 0xCCCCCCCCu);
    SetLastError(MARK);
    result = GetProcessMemoryInfo(process, &counters, cb);
    error = GetLastError();
    for (i = 0; i < sizeof(COUNTERS) / 4; i++) {
        if (words[i] != 0xCCCCCCCCu) {
            written = i + 1;
        }
    }
    put(name);
    put(" result=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put(" cb=");
    put_hex(counters.cb);
    put(" words=");
    put_hex(written);
    put("\r\n");
}

static void sample(COUNTERS *counters) {
    fill(counters, 0);
    GetProcessMemoryInfo(GetCurrentProcess(), counters, 44);
}

__declspec(noreturn) void entry(void) {
    COUNTERS before;
    COUNTERS reserved;
    COUNTERS committed;
    COUNTERS touched;
    COUNTERS freed;
    COUNTERS other;
    char *block;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("procmem: start\r\n");

    shape("cb.0", GetCurrentProcess(), 0);
    shape("cb.39", GetCurrentProcess(), 39);
    shape("cb.40", GetCurrentProcess(), 40);
    shape("cb.43", GetCurrentProcess(), 43);
    shape("cb.44", GetCurrentProcess(), 44);
    shape("cb.55", GetCurrentProcess(), 55);
    shape("cb.56", GetCurrentProcess(), 56);
    shape("cb.60", GetCurrentProcess(), 60);
    shape("cb.1000", GetCurrentProcess(), 1000);
    shape("null", NULL, 44);
    shape("null.small", NULL, 8);
    shape("thread", GetCurrentThread(), 44);
    shape("limited", OpenProcess(0x1000, FALSE, GetCurrentProcessId()), 44);
    shape("query", OpenProcess(0x0400, FALSE, GetCurrentProcessId()), 44);
    shape("vmread", OpenProcess(0x0010, FALSE, GetCurrentProcessId()), 44);
    shape("terminate", OpenProcess(0x0001, FALSE, GetCurrentProcessId()), 44);

    sample(&before);
    line("now.working", before.working != 0 && before.peak_working >= before.working);
    line("now.pagefile", before.pagefile != 0 && before.peak_pagefile >= before.pagefile);
    line("now.private", before.private_usage == before.pagefile);
    line("now.faults", before.faults != 0);
    fill(&other, 0);
    GetProcessMemoryInfo(GetCurrentProcess(), &other, 56);
    line("now.private.working", other.beyond[0] != 0 && other.beyond[0] <= other.working);
    line("now.shared.commit.high", other.beyond[2]);
    line("now.quota", other.peak_paged >= other.paged && other.peak_nonpaged >= other.nonpaged);

    block = VirtualAlloc(NULL, BLOCK, MEM_RESERVE, PAGE_READWRITE);
    sample(&reserved);
    line("reserve.pagefile", reserved.pagefile < before.pagefile + BLOCK / 2);
    VirtualAlloc(block, BLOCK, MEM_COMMIT, PAGE_READWRITE);
    /* 確定しただけのページを作業セットに入れるかは実装で違うので、触った後は確定する前と比べる。 */
    sample(&committed);
    line("commit.pagefile", committed.pagefile >= reserved.pagefile + BLOCK);
    for (i = 0; i < BLOCK; i += 4096) {
        block[i] = 1;
    }
    sample(&touched);
    line("touch.working", touched.working >= reserved.working + BLOCK / 2);
    line("touch.faults", touched.faults > reserved.faults);
    VirtualFree(block, 0, MEM_RELEASE);
    sample(&freed);
    line("free.working", freed.working + BLOCK / 2 <= touched.working);
    line("free.pagefile", freed.pagefile + BLOCK / 2 <= touched.pagefile);
    line("free.peak.working", freed.peak_working >= touched.working);
    line("free.peak.pagefile", freed.peak_pagefile >= touched.pagefile);
    line("free.faults", freed.faults >= touched.faults);

    fill(&other, 0);
    SetLastError(MARK);
    line("k32", K32GetProcessMemoryInfo(GetCurrentProcess(), &other, 40));
    line("k32.error", GetLastError());
    line("k32.working", other.working != 0 && other.cb == 40);

    put("procmem: end\r\n");
    ExitProcess(42);
}
