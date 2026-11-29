/*
 * 壁時計と時刻の変換の縦断シナリオ (kernel32 の GetSystemTimeAsFileTime・GetTimeZoneInformation・
 * FileTimeToLocalFileTime・FileTimeToSystemTime、msvcrt.dll の time):
 *
 * - 壁時計は実行のたびに変わるので、値ではなく関係を書く: 二度読んだ壁時計は戻らず、time の値は
 *   前後で読んだ壁時計の秒の間にあり、timer へ同じ値を書く。地方時へ変えた値に Bias (分) を足すと
 *   元の UTC に戻る。
 * - FileTimeToSystemTime は決まった FILETIME (1601 年の始め、閏年の 2 月 29 日、100 で割り切れる年、
 *   変えられる最大と、その次) の年・月・曜日・日・時・分・秒・ミリ秒を書く。
 *
 * 各行の前に最後のエラーを 1234 にし、関数の値と最後のエラーを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

#define MARK 1234u
#define UNIX_EPOCH 116444736000000000ull
#define MINUTE 600000000ll

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void put_number(DWORD value) {
    char digits[11];
    int at = 10;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10u);
        value /= 10u;
    } while (value != 0);
    put(digits + at);
}

/* FILETIME を秒にする (64 ビットの割り算の助けの関数を使わない)。 */
static unsigned long long seconds_of(unsigned long long ticks) {
    unsigned long long quotient = 0;
    unsigned long long rest = 0;
    int bit;
    for (bit = 63; bit >= 0; bit--) {
        rest = rest << 1 | ((ticks >> bit) & 1u);
        quotient <<= 1;
        if (rest >= 10000000u) {
            rest -= 10000000u;
            quotient |= 1u;
        }
    }
    return quotient;
}

static void wall(void) {
    unsigned long long before = 0;
    unsigned long long after = 0;
    long stored = 0;
    long now;
    SetLastError(MARK);
    GetSystemTimeAsFileTime(&before);
    result("wall.error", 0);
    now = time(&stored);
    GetSystemTimeAsFileTime(&after);
    line("wall.forward", after >= before);
    line("time.between", (unsigned long long)now >= seconds_of(before - UNIX_EPOCH) &&
                             (unsigned long long)now <= seconds_of(after - UNIX_EPOCH));
    line("time.stored", stored == now);
    line("time.null", time(NULL) >= now);
}

static void zone(void) {
    TIME_ZONE_INFORMATION info;
    unsigned long long utc = 0;
    unsigned long long local = 0;
    unsigned long long fixed = 0x0123456789ABCDEFull;
    DWORD id;
    SetLastError(MARK);
    id = GetTimeZoneInformation(&info);
    result("zone.id", id);
    line("zone.daylight_month", info.daylight_date.month);
    line("zone.standard_month", info.standard_date.month);
    GetSystemTimeAsFileTime(&utc);
    SetLastError(MARK);
    result("local.now", (DWORD)FileTimeToLocalFileTime(&utc, &local));
    line("local.now.back", local + (unsigned long long)((long long)info.bias * MINUTE) == utc);
    SetLastError(MARK);
    result("local.fixed", (DWORD)FileTimeToLocalFileTime(&fixed, &local));
    line("local.fixed.back", local + (unsigned long long)((long long)info.bias * MINUTE) == fixed);
}

static void civil(const char *name, unsigned long long ticks) {
    SYSTEMTIME out;
    BOOL ok;
    out.year = out.month = out.weekday = out.day = 0xCCCC;
    out.hour = out.minute = out.second = out.milliseconds = 0xCCCC;
    SetLastError(MARK);
    ok = FileTimeToSystemTime(&ticks, &out);
    put(name);
    put("=");
    put_number((DWORD)ok);
    put(" error=");
    put_number(GetLastError());
    if (ok) {
        put(" ");
        put_number(out.year);
        put("-");
        put_number(out.month);
        put("-");
        put_number(out.day);
        put(" w");
        put_number(out.weekday);
        put(" ");
        put_number(out.hour);
        put(":");
        put_number(out.minute);
        put(":");
        put_number(out.second);
        put(".");
        put_number(out.milliseconds);
    }
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("clock: start\r\n");
    wall();
    zone();
    civil("civil.zero", 0);
    civil("civil.tick", 1);
    civil("civil.millisecond", 10000);
    civil("civil.day_end", 863999999999ull);
    civil("civil.year_end_1601", 315359999999999ull);
    civil("civil.unix", UNIX_EPOCH);
    civil("civil.leap_2000", 125963012967890000ull);
    civil("civil.end_2000", 126227807999990000ull);
    civil("civil.end_1700", 31556735999990000ull);
    civil("civil.march_2100", 157520160000000000ull);
    civil("civil.feb28_1900", 94405788000000000ull);
    civil("civil.end_9999", 2650467743999990000ull);
    civil("civil.largest", 0x7FFFFFFFFFFFFFFFull);
    civil("civil.too_large", 0x8000000000000000ull);
    civil("civil.all_ones", 0xFFFFFFFFFFFFFFFFull);
    put("clock: exit\r\n");
    ExitProcess(42);
}
