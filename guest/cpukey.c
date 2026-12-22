/*
 * 一つ目の CPU の説明のキー HARDWARE\DESCRIPTION\System\CentralProcessor\0 (advapi32 の RegOpenKeyExW・RegQueryValueExW)。体験版 35b2 の
 * Unity は、これを HKEY_CURRENT_USER、HKEY_LOCAL_MACHINE の順に開いて ProcessorNameString を読む。
 *
 * CPU は機械ごとに違うので、値の中身は書かず、CPUID の名乗る名前とちょうど同じか (名乗らないなら値が無いか) を書く。
 * 呼ぶ前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned long LSTATUS;
typedef HANDLE HKEY;
typedef unsigned short WCHAR16;

IMPORT LSTATUS WINAPI RegOpenKeyExW(HKEY key, const WCHAR16 *name, DWORD options, DWORD access, HKEY *result);
IMPORT LSTATUS WINAPI RegCreateKeyW(HKEY key, const WCHAR16 *name, HKEY *result);
IMPORT LSTATUS WINAPI RegDeleteKeyW(HKEY key, const WCHAR16 *name);
IMPORT LSTATUS WINAPI RegQueryValueExW(HKEY key, const WCHAR16 *name, DWORD *reserved, DWORD *type, unsigned char *data, DWORD *size);
IMPORT LSTATUS WINAPI RegCloseKey(HKEY key);

IMPORT BOOL WINAPI QueryPerformanceFrequency(unsigned long long *rate);
IMPORT BOOL WINAPI QueryPerformanceCounter(unsigned long long *count);
IMPORT void WINAPI Sleep(DWORD ms);

#define MARK 1234u
#define KEY_QUERY_VALUE 1u
#define KEY_WOW64_64KEY 0x100u
#define KEY_WOW64_32KEY 0x200u
#define HKCU ((HKEY)(unsigned int)0x80000001u)
#define HKLM ((HKEY)(unsigned int)0x80000002u)
#define UNITS 128u

static const WCHAR16 PATH[] = L"HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0";

static void cpuid(DWORD leaf, DWORD regs[4]) {
    DWORD a = leaf, b, c = 0, d;
    __asm__ volatile("cpuid" : "+a"(a), "=b"(b), "+c"(c), "=d"(d));
    regs[0] = a;
    regs[1] = b;
    regs[2] = c;
    regs[3] = d;
}

static HKEY open_at(const char *label, HKEY root, const WCHAR16 *path, DWORD access) {
    HKEY got = NULL;
    SetLastError(MARK);
    line(label, RegOpenKeyExW(root, path, 0, access, &got));
    line("  error", GetLastError());
    line("  null", got == NULL);
    return got;
}

static HKEY open(const char *label, HKEY root, DWORD access) {
    return open_at(label, root, PATH, access);
}

/* 作ったキーは、HKEY_CURRENT_USER のどの見え方でも同じキー。 */
static void views(void) {
    static const WCHAR16 MADE[] = L"Software\\SakeCpuKey";
    HKEY key = NULL;
    line("create", RegCreateKeyW(HKCU, MADE, &key));
    RegCloseKey(key);
    RegCloseKey(open_at("made", HKCU, MADE, KEY_QUERY_VALUE));
    RegCloseKey(open_at("made64", HKCU, MADE, KEY_QUERY_VALUE | KEY_WOW64_64KEY));
    RegCloseKey(open_at("made32", HKCU, MADE, KEY_QUERY_VALUE | KEY_WOW64_32KEY));
    open_at("made both", HKCU, MADE, KEY_QUERY_VALUE | KEY_WOW64_64KEY | KEY_WOW64_32KEY);
    line("delete", RegDeleteKeyW(HKCU, MADE));
}

/* 値 name が、CPU の名乗る名前 named (無ければ NULL) とちょうど同じか。 */
static void same(HKEY key, const char *label, const WCHAR16 *name, const char *named) {
    WCHAR16 data[UNITS];
    DWORD type = 0x55u, size = sizeof data, len = 0;
    LSTATUS status;
    int agrees;
    SetLastError(MARK);
    status = RegQueryValueExW(key, name, NULL, &type, (unsigned char *)data, &size);
    line(label, GetLastError());
    if (named == NULL) {
        agrees = status == 2;
    } else {
        while (named[len] != 0) {
            len++;
        }
        agrees = status == 0 && type == 1 && size == (len + 1) * 2;
        for (; agrees && len != 0; len--) {
            agrees = data[len - 1] == (unsigned char)named[len - 1];
        }
    }
    line("  agrees", (DWORD)agrees);
}

/* RDTSC の刻みの数。 */
static unsigned long long stamp(void) {
    DWORD low, high;
    __asm__ volatile("rdtsc" : "=a"(low), "=d"(high));
    return ((unsigned long long)high << 32) | low;
}

/* 100 ミリ秒の間の RDTSC の刻みの速さが、~MHz の値の 9 割から 11 割か。 */
static void speed(HKEY key) {
    unsigned long long rate, start, now;
    unsigned long long first, ticks;
    DWORD value = 0, type = 0x55u, size = sizeof value, tenths, measured;
    SetLastError(MARK);
    line("speed", RegQueryValueExW(key, L"~MHz", NULL, &type, (unsigned char *)&value, &size));
    line("  error", GetLastError());
    line("  type", type);
    line("  size", size);
    QueryPerformanceFrequency(&rate);
    tenths = (DWORD)rate / 10u;
    QueryPerformanceCounter(&start);
    first = stamp();
    do {
        Sleep(10);
        QueryPerformanceCounter(&now);
    } while ((DWORD)(now - start) < tenths);
    ticks = stamp() - first;
    /* 刻みの数を、過ぎた時間の 100 万分の 1 秒の数で割る。どちらも 1024 分の 1 にして 32 ビットに収める。 */
    measured = (DWORD)(ticks >> 10) / ((DWORD)(now - start) / ((DWORD)rate / 1000000u) / 1024u);
    line("  near", measured > value / 10u * 9u && measured < value / 10u * 11u);
}

static void check(HKEY key) {
    DWORD regs[4];
    char text[49];
    DWORD i;
    cpuid(0, regs);
    for (i = 0; i < 4; i++) {
        text[i] = (char)(regs[1] >> (i * 8));
        text[4 + i] = (char)(regs[3] >> (i * 8));
        text[8 + i] = (char)(regs[2] >> (i * 8));
    }
    text[12] = 0;
    same(key, "vendor", L"VendorIdentifier", text);
    cpuid(0x80000000u, regs);
    if (regs[0] >= 0x80000004u) {
        for (i = 0; i < 48; i++) {
            if (i % 16 == 0) {
                cpuid(0x80000002u + i / 16, regs);
            }
            text[i] = (char)(regs[i % 16 / 4] >> (i % 4 * 8));
        }
        text[48] = 0;
        same(key, "name", L"ProcessorNameString", text);
    } else {
        same(key, "name", L"ProcessorNameString", NULL);
    }
    speed(key);
    line("close", RegCloseKey(key));
}

void entry(void) {
    HKEY key;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cpukey: start\r\n");
    views();
    open("user", HKCU, KEY_QUERY_VALUE);
    open("user64", HKCU, KEY_QUERY_VALUE | KEY_WOW64_64KEY);
    key = open("machine", HKLM, KEY_QUERY_VALUE);
    check(key);
    key = open("machine64", HKLM, KEY_QUERY_VALUE | KEY_WOW64_64KEY);
    check(key);
    put("cpukey: end\r\n");
    ExitProcess(42);
}
