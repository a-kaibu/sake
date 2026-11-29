/*
 * 暦の縦断シナリオ (msvcrt.dll の gmtime・localtime):
 *
 * - gmtime: 0、日の終わり、閏日 (2000 年 2 月 29 日)、世紀の年、2038 年 1 月 19 日 3 時 14 分 7 秒
 *   (32 ビットの time_t の最後)、負の値の欄と errno (Windows 実機は -43200 秒 (12 時間) までの負の値も
 *   1970 年 1 月 1 日として欄を負にして返す)。
 * - localtime: 負の値。1970 年の 3 日目より後で 2038 年の 3 日前より前の時刻では、GetTimeZoneInformation の
 *   Bias (分) だけずらした gmtime と全ての欄が同じで、夏時間でない (ホストの時間帯によらない関係を書く)。
 * - 結果の置き場: gmtime と localtime は同じ置き場を返し、次の呼び出しが上書きする。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"
#include "win.h"

struct tm {
    int tm_sec;
    int tm_min;
    int tm_hour;
    int tm_mday;
    int tm_mon;
    int tm_year;
    int tm_wday;
    int tm_yday;
    int tm_isdst;
};
IMPORT struct tm *gmtime(const long *timer);
IMPORT struct tm *localtime(const long *timer);

static void fields(const char *name, const struct tm *tm) {
    if (tm == NULL) {
        fprintf(stdout, "%s=null errno=%d\n", name, *_errno());
        return;
    }
    fprintf(stdout, "%s=%d-%d-%d %d:%d:%d w%d y%d dst%d errno=%d\n", name, tm->tm_year, tm->tm_mon, tm->tm_mday, tm->tm_hour,
            tm->tm_min, tm->tm_sec, tm->tm_wday, tm->tm_yday, tm->tm_isdst, *_errno());
}

static void utc(const char *name, long value) {
    *_errno() = 0;
    fields(name, gmtime(&value));
}

static int same(const struct tm *a, const struct tm *b) {
    return a->tm_sec == b->tm_sec && a->tm_min == b->tm_min && a->tm_hour == b->tm_hour && a->tm_mday == b->tm_mday &&
           a->tm_mon == b->tm_mon && a->tm_year == b->tm_year && a->tm_wday == b->tm_wday && a->tm_yday == b->tm_yday;
}

/* localtime(value) の欄が、Bias だけずらした gmtime の欄と同じで、夏時間でないか。 */
static void local(const char *name, long value, LONG bias) {
    struct tm want;
    struct tm *got;
    long shifted = value - bias * 60;
    struct tm *expected = gmtime(&shifted);
    if (expected == NULL) {
        fprintf(stdout, "%s=no_utc\n", name);
        return;
    }
    want = *expected;
    *_errno() = 0;
    got = localtime(&value);
    if (got == NULL) {
        fprintf(stdout, "%s=null errno=%d\n", name, *_errno());
        return;
    }
    fprintf(stdout, "%s.shifted=%d %s.dst=%d errno=%d\n", name, same(got, &want), name, got->tm_isdst, *_errno());
}

void entry(void) {
    TIME_ZONE_INFORMATION zone;
    long a = 400000;
    long b = 951782400;
    long negative = -1;
    long minus_day = -86400;
    struct tm *first;
    struct tm *second;
    struct tm *third;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    fprintf(stdout, "calendar: start\n");
    utc("gm.zero", 0);
    utc("gm.second", 1);
    utc("gm.day_end", 86399);
    utc("gm.day", 86400);
    utc("gm.year_1971", 31536000);
    utc("gm.leap_1972", 68169600);
    utc("gm.leap_2000", 951782400);
    utc("gm.march_2000", 951868800);
    utc("gm.end_2000", 978307199);
    utc("gm.y2026", 1767225600);
    utc("gm.last_day", 0x7FFFFFFF - 86400);
    utc("gm.last", 0x7FFFFFFF);
    utc("gm.minus_one", -1);
    utc("gm.minus_hour_minute_second", -3661);
    utc("gm.minus_half_day", -43200);
    utc("gm.minus_half_day_and_second", -43201);
    utc("gm.minus_day", -86400);
    utc("gm.most_negative", (long)0x80000000u);

    GetTimeZoneInformation(&zone);
    *_errno() = 0;
    fields("local.minus_one", localtime(&negative));
    *_errno() = 0;
    fields("local.minus_day", localtime(&minus_day));
    local("local.four_days", 4 * 86400 + 12345, zone.bias);
    local("local.leap_2000", 951782400 + 3600, zone.bias);
    local("local.y2026", 1767225600 + 45296, zone.bias);
    local("local.late", 0x7FFFFFFF - 4 * 86400, zone.bias);

    first = gmtime(&a);
    second = gmtime(&b);
    fprintf(stdout, "buffer.gmtime_again=%d buffer.overwritten=%d\n", first == second, first->tm_year == 100);
    third = localtime(&a);
    fprintf(stdout, "buffer.localtime_shared=%d\n", third == first);
    fprintf(stdout, "calendar: done\n");
    fflush(stdout);
    ExitProcess(42);
}
