/*
 * 吉里吉里2 の起動の初めに呼ぶ kernel32 の小さな関数の縦断シナリオ (GlobalMemoryStatus・InterlockedIncrement・
 * InterlockedDecrement・InterlockedExchange・InterlockedCompareExchange・IsDBCSLeadByte・GetLocalTime・GetSystemTime・CompareStringA)。
 *
 * - GlobalMemoryStatus: 書く長さ (渡した dwLength に関わらず)、仮想の空間の大きさ、物理と頁ファイルの値、使用率の範囲、
 *   空きが全体を超えないこと。
 * - Interlocked*: 返す値 (増減は新しい値、交換は前の値)、書いた値、32 ビットで回ること、4 の倍数でない番地。
 * - IsDBCSLeadByte: 256 のバイトが IsDBCSLeadByteEx(CP_ACP) と同じこと、先頭のバイトの数。
 * - GetLocalTime・GetSystemTime: GetSystemTimeAsFileTime から FileTimeToLocalFileTime・FileTimeToSystemTime で
 *   求めた時刻と (前後の二つのどちらかに) 分まで合うこと、ミリ秒と曜日の範囲。
 * - CompareStringA: 同じ文字列 (長さを渡す・-1・NORM_IGNORECASE) は CSTR_EQUAL。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD length;
    DWORD load;
    DWORD total_phys;
    DWORD avail_phys;
    DWORD total_page;
    DWORD avail_page;
    DWORD total_virtual;
    DWORD avail_virtual;
} MEMORY_STATUS;


IMPORT void WINAPI GlobalMemoryStatus(MEMORY_STATUS *status);
IMPORT LONG WINAPI InterlockedIncrement(volatile LONG *value);
IMPORT LONG WINAPI InterlockedDecrement(volatile LONG *value);
IMPORT LONG WINAPI InterlockedExchange(volatile LONG *target, LONG value);
IMPORT LONG WINAPI InterlockedCompareExchange(volatile LONG *target, LONG value, LONG comparand);
IMPORT BOOL WINAPI IsDBCSLeadByte(unsigned char byte);
IMPORT BOOL WINAPI IsDBCSLeadByteEx(DWORD code_page, unsigned char byte);
IMPORT void WINAPI GetLocalTime(SYSTEMTIME *time);
IMPORT void WINAPI GetSystemTime(SYSTEMTIME *time);
IMPORT int WINAPI CompareStringA(DWORD locale, DWORD flags, const char *a, int a_len, const char *b, int b_len);

#define MARK 1234u
#define LOCALE_USER_DEFAULT 0x400u
#define NORM_IGNORECASE 0x1u

static void status(const char *name, DWORD given) {
    MEMORY_STATUS s;
    unsigned char *bytes = (unsigned char *)&s;
    DWORD i;
    for (i = 0; i < sizeof s; i++) {
        bytes[i] = 0xEE;
    }
    s.length = given;
    SetLastError(MARK);
    GlobalMemoryStatus(&s);
    put(name);
    put(" error=");
    put_hex(GetLastError());
    put(" length=");
    put_hex(s.length);
    put(" load_ok=");
    put_hex(s.load <= 100);
    put(" total_phys=");
    put_hex(s.total_phys);
    put(" avail_phys_ok=");
    put_hex(s.avail_phys != 0 && s.avail_phys <= s.total_phys);
    put(" total_page=");
    put_hex(s.total_page);
    put(" avail_page_ok=");
    put_hex(s.avail_page != 0 && s.avail_page <= s.total_page);
    put(" total_virtual=");
    put_hex(s.total_virtual);
    put(" avail_virtual_ok=");
    put_hex(s.avail_virtual != 0 && s.avail_virtual < s.total_virtual);
    put("\r\n");
}

static void interlocked(const char *name, LONG answer, LONG after) {
    put(name);
    put("=");
    put_hex((DWORD)answer);
    put(" after=");
    put_hex((DWORD)after);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void compare(const char *name, DWORD flags, const char *a, int a_len, const char *b, int b_len) {
    int answer;
    SetLastError(MARK);
    answer = CompareStringA(LOCALE_USER_DEFAULT, flags, a, a_len, b, b_len);
    put(name);
    put("=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static int same_minute(const SYSTEMTIME *a, const SYSTEMTIME *b) {
    return a->year == b->year && a->month == b->month && a->day == b->day && a->weekday == b->weekday &&
           a->hour == b->hour && a->minute == b->minute;
}

static void expected(SYSTEMTIME *time, int local) {
    unsigned long long now;
    unsigned long long converted;
    GetSystemTimeAsFileTime(&now);
    converted = now;
    if (local) {
        FileTimeToLocalFileTime(&now, &converted);
    }
    FileTimeToSystemTime(&converted, time);
}

static void stamp(const char *name, int local) {
    SYSTEMTIME before;
    SYSTEMTIME got;
    SYSTEMTIME after;
    expected(&before, local);
    SetLastError(MARK);
    if (local) {
        GetLocalTime(&got);
    } else {
        GetSystemTime(&got);
    }
    put(name);
    put(" error=");
    put_hex(GetLastError());
    expected(&after, local);
    put(" matches=");
    put_hex(same_minute(&before, &got) || same_minute(&after, &got));
    put(" millis_ok=");
    put_hex(got.milliseconds < 1000);
    put("\r\n");
}

void entry(void) {
    static unsigned char raw[12];
    volatile LONG value = 5;
    volatile LONG *odd = (volatile LONG *)(raw + 1);
    LONG answer;
    DWORD leads = 0;
    DWORD differ = 0;
    DWORD byte;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("krkrboot: start\r\n");

    status("memory", sizeof(MEMORY_STATUS));
    status("memory.zero_length", 0);
    status("memory.big_length", 0x100);

    SetLastError(MARK);
    answer = InterlockedIncrement(&value);
    interlocked("increment", answer, value);
    SetLastError(MARK);
    answer = InterlockedDecrement(&value);
    interlocked("decrement", answer, value);
    SetLastError(MARK);
    answer = InterlockedExchange(&value, 9);
    interlocked("exchange", answer, value);
    value = 0x7FFFFFFF;
    SetLastError(MARK);
    answer = InterlockedIncrement(&value);
    interlocked("increment.wrap", answer, value);
    value = 0;
    SetLastError(MARK);
    answer = InterlockedDecrement(&value);
    interlocked("decrement.wrap", answer, value);
    *odd = 41;
    SetLastError(MARK);
    answer = InterlockedIncrement(odd);
    interlocked("increment.odd", answer, *odd);
    SetLastError(MARK);
    answer = InterlockedExchange(odd, -3);
    interlocked("exchange.odd", answer, *odd);
    value = 5;
    SetLastError(MARK);
    answer = InterlockedCompareExchange(&value, 8, 5);
    interlocked("compare", answer, value);
    SetLastError(MARK);
    answer = InterlockedCompareExchange(&value, 1, 5);
    interlocked("compare.differs", answer, value);
    SetLastError(MARK);
    answer = InterlockedCompareExchange(odd, 7, -3);
    interlocked("compare.odd", answer, *odd);

    SetLastError(MARK);
    for (byte = 0; byte < 256; byte++) {
        BOOL lead = IsDBCSLeadByte((unsigned char)byte);
        if (lead) {
            leads++;
        }
        if (lead != IsDBCSLeadByteEx(0, (unsigned char)byte)) {
            differ++;
        }
    }
    line("lead.count", leads);
    line("lead.differ", differ);
    line("lead.error", GetLastError());

    stamp("local", 1);
    stamp("system", 0);

    compare("compare.same", 0, "$(exepath)\\savedata", 10, "$(exepath)", 10);
    compare("compare.terminated", 0, "abc", -1, "abc", -1);
    compare("compare.ignorecase", NORM_IGNORECASE, "Data.xp3", -1, "Data.xp3", -1);
    compare("compare.empty", 0, "", 0, "", 0);
    put("krkrboot: exit\r\n");
    ExitProcess(42);
}
