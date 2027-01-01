#include "internal.h"

/* ---- 時刻の組み立てと文字列 (mktime・difftime・clock・asctime・ctime・_strdate・_strtime) --------- */

IMPORT void WINAPI GetLocalTime(SYSTEMTIME *time);

/* DLL を読み込んだ時刻 (100 ナノ秒)。 */
static u64 clock_origin;

void clock_start(void) {
    GetSystemTimeAsFileTime(&clock_origin);
}

/* プロセスが始まってからのミリ秒 (CLOCKS_PER_SEC は 1000)。 */
long clock(void) {
    u64 now = 0;
    GetSystemTimeAsFileTime(&now);
    now -= clock_origin;
    divide(&now, 10000u);
    return (long)now;
}

/* 負の時刻は 0 と EINVAL (差が負になるのは許す)。 */
double difftime(stamp later, stamp earlier) {
    if (later < 0 || earlier < 0) {
        set_errno(EINVAL);
        return 0.0;
    }
    return (double)later - (double)earlier;
}

/* 1970 年 1 月 1 日からの日数 (civil_of の逆)。year は西暦、month は 0 から 11。 */
static long days_of(long year, long month, long day) {
    long shifted = year - (month < 2L ? 1L : 0L);
    long era = shifted / 400L;
    long of_era = shifted - era * 400L;
    long in_year = (153L * (month > 1L ? month - 2L : month + 10L) + 2L) / 5L + day - 1L;
    long in_era = of_era * 365L + of_era / 4L - of_era / 100L + in_year;
    return era * 146097L + in_era - 719468L;
}

/* msvcrt の mktime と同じ: tm を地方時として欄の繰り上がりを直し、time_t の秒を返して tm を直した欄にする。
 * 表せない時刻は -1 と EINVAL。夏時間の規則の無い時間帯だけを扱う (localtime と同じ)。 */
stamp mktime(int *tm) {
    TIME_ZONE_INFORMATION zone;
    long months;
    long year;
    long month;
    long long local;
    long long seconds;
    if (tm == NULL) {
        invalid_parameter();
        return -1;
    }
    months = tm[4] % 12;
    year = (long)tm[5] + tm[4] / 12;
    if (months < 0L) {
        months += 12L;
        year -= 1L;
    }
    month = months;
    if (year < 69L || year > (long)(LAST_YEAR - 1900) + 1L) {
        set_errno(EINVAL);
        return -1;
    }
    if (getenv("TZ") != NULL) {
        CrtUnsupported("mktime", "環境変数 TZ の時間帯");
        return -1;
    }
    GetTimeZoneInformation(&zone);
    if (zone.daylight_date.month != 0 && zone.daylight_bias != 0) {
        CrtUnsupported("mktime", "夏時間の規則のある時間帯");
        return -1;
    }
    local = (long long)(days_of(year + 1900L, month, 1L) + (long long)tm[3] - 1) * DAY_SECONDS + (long long)tm[2] * 3600 +
            (long long)tm[1] * 60 + (long long)tm[0];
    seconds = local + (long long)(zone.bias + zone.standard_bias) * 60;
    if (seconds < 0 || seconds > (long long)TIME_MAX) {
        set_errno(EINVAL);
        return -1;
    }
    if (seconds <= 3LL * DAY_SECONDS || seconds >= (long long)TIME_MAX - 3LL * DAY_SECONDS) {
        CrtUnsupported("mktime", "1970 年の 3 日目まで と time_t の最後の 3 日の時刻");
        return -1;
    }
    calendar_of((stamp)local, tm);
    return (stamp)seconds;
}

static const char *const SHORT_DAYS[7] = {"Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"};
static const char *const SHORT_MONTHS[12] = {"Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"};

static char *two_digits(char *to, int value, char after) {
    to[0] = (char)('0' + value / 10 % 10);
    to[1] = (char)('0' + value % 10);
    to[2] = after;
    return to + 3;
}

/* "Wed Jan 02 02:03:55 1980\n"。欄が範囲の外なら NULL と EINVAL。 */
char *asctime(const int *tm) {
    char *text;
    char *at;
    int year;
    int index;
    if (tm == NULL || tm[0] < 0 || tm[0] > 59 || tm[1] < 0 || tm[1] > 59 || tm[2] < 0 || tm[2] > 23 || tm[3] < 1 ||
        tm[3] > 31 || tm[4] < 0 || tm[4] > 11 || tm[5] < 0 || tm[5] > 8099 || tm[6] < 0 || tm[6] > 6) {
        invalid_parameter();
        return NULL;
    }
    text = thread_data()->date_text;
    for (index = 0; index < 3; index++) {
        text[index] = SHORT_DAYS[tm[6]][index];
        text[4 + index] = SHORT_MONTHS[tm[4]][index];
    }
    text[3] = ' ';
    text[7] = ' ';
    at = two_digits(text + 8, tm[3], ' ');
    at = two_digits(at, tm[2], ':');
    at = two_digits(at, tm[1], ':');
    at = two_digits(at, tm[0], ' ');
    year = tm[5] + 1900;
    at = two_digits(at, year / 100, '0');
    at = two_digits(at - 1, year % 100, '\n');
    at[0] = 0;
    return text;
}

char *ctime(const stamp *timer) {
    const int *tm;
    if (timer == NULL) {
        invalid_parameter();
        return NULL;
    }
    /* 負の時刻は、errno を変えない localtime と違って EINVAL。 */
    if (*timer < 0) {
        set_errno(EINVAL);
        return NULL;
    }
    tm = localtime(timer);
    return tm == NULL ? NULL : asctime(tm);
}

static WCHAR *date_widened(const char *text) {
    WCHAR *units = thread_data()->date_units;
    int index = 0;
    if (text == NULL) {
        return NULL;
    }
    do {
        units[index] = (unsigned char)text[index];
    } while (text[index++] != 0);
    return units;
}

WCHAR *_wasctime(const int *tm) {
    return date_widened(asctime(tm));
}

WCHAR *_wctime(const stamp *timer) {
    return date_widened(ctime(timer));
}

/* 地方時の "MM/DD/YY"。 */
char *_strdate(char *to) {
    SYSTEMTIME now;
    char *at;
    GetLocalTime(&now);
    at = two_digits(to, now.month, '/');
    at = two_digits(at, now.day, '/');
    two_digits(at, now.year % 100, 0);
    return to;
}

/* 地方時の "HH:MM:SS"。 */
char *_strtime(char *to) {
    SYSTEMTIME now;
    char *at;
    GetLocalTime(&now);
    at = two_digits(to, now.hour, ':');
    at = two_digits(at, now.minute, ':');
    two_digits(at, now.second, 0);
    return to;
}

static WCHAR *widen_into(WCHAR *to, const char *text) {
    int index = 0;
    do {
        to[index] = (unsigned char)text[index];
    } while (text[index++] != 0);
    return to;
}

WCHAR *_wstrdate(WCHAR *to) {
    char text[9];
    return widen_into(to, _strdate(text));
}

WCHAR *_wstrtime(WCHAR *to) {
    char text[9];
    return widen_into(to, _strtime(text));
}
