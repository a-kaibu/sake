#include "internal.h"

/* ---- 時刻 (time) ------------------------------------------------------------------------- */

/* 1970 年 1 月 1 日 0 時 (UTC) の FILETIME。 */
#define UNIX_EPOCH 116444736000000000ull

/* msvcrt の time と同じ: GetSystemTimeAsFileTime の UTC を 1970 年からの秒にし、timer があれば書く。
 * time_t で表せない時刻 (1970 年より前と TIME_MAX より後) は
 * Windows で測っていないので止める。 */
stamp time(stamp *timer) {
    unsigned long long now = 0;
    unsigned long long seconds;
    GetSystemTimeAsFileTime(&now);
    if (now < UNIX_EPOCH) {
        CrtUnsupported("time", "1970 年より前の時刻");
        return -1;
    }
    /* 100 ナノ秒から秒へ。 */
    seconds = now - UNIX_EPOCH;
    divide(&seconds, 10000000u);
    if (seconds > (unsigned long long)TIME_MAX) {
        CrtUnsupported("time", "time_t の最後より後の時刻");
        return -1;
    }
    if (timer != NULL) {
        *timer = (stamp)seconds;
    }
    return (stamp)seconds;
}

/* 32 ビットの time_t の time。2038 年 1 月 19 日より後は表せない (Windows で測っていないので止める)。 */
long _time32(long *timer) {
    stamp now = time(NULL);
    if (now > 0x7FFFFFFF) {
        CrtUnsupported("_time32", "2038 年 1 月 19 日より後の時刻");
        return -1;
    }
    if (timer != NULL) {
        *timer = (long)now;
    }
    return (long)now;
}

/* ---- 暦 (gmtime・localtime) -------------------------------------------------------------- */

#define DAY_SECONDS 86400L

/* 1970 年 1 月 1 日からの日数 days (0 以上) の年月日と曜日と年の中の日を、tm (msvcrt の struct tm の欄の順) へ。
 * 400 年 (146097 日) ごとに同じ暦が回るので、1600 年 3 月 1 日からの日数にして、400 年・100 年・4 年・1 年の
 * 周期で割る (3 月から数えると閏日が年の最後に来る)。 */
static void civil_of(long days, int *tm) {
    long shifted = days + 135080L; /* 1600 年 3 月 1 日から 1970 年 1 月 1 日までの日数。 */
    long era = shifted / 146097L;
    long in_era = shifted % 146097L;
    long years = (in_era - in_era / 1460L + in_era / 36524L - in_era / 146096L) / 365L;
    long in_year = in_era - (365L * years + years / 4L - years / 100L);
    long month_index = (5L * in_year + 2L) / 153L; /* 0 が 3 月。 */
    long day = in_year - (153L * month_index + 2L) / 5L + 1L;
    long month = month_index < 10L ? month_index + 2L : month_index - 10L; /* 0 が 1 月。 */
    long year = 1600L + era * 400L + years + (month < 2L ? 1L : 0L);
    int leap = (year % 4L == 0L && year % 100L != 0L) || year % 400L == 0L;
    /* 1 月 1 日からの日数: 3 月からの日数に 1 月と 2 月の日数を足すか、1 月・2 月なら前の年の 3 月からの日数から引く。 */
    long yday = month < 2L ? in_year - 306L : in_year + 59L + (long)leap;
    tm[3] = (int)day;
    tm[4] = (int)month;
    tm[5] = (int)(year - 1900L);
    tm[6] = (int)((days + 4L) % 7L); /* 1970 年 1 月 1 日は木曜 (4)。 */
    tm[7] = (int)yday;
}

/* 0 以上の時刻 seconds の UTC の欄を tm へ。夏時間でない。 */
static void calendar_of(stamp seconds, int *tm) {
    long in_day = (long)(seconds % DAY_SECONDS);
    tm[0] = (int)(in_day % 60L);
    tm[1] = (int)(in_day / 60L % 60L);
    tm[2] = (int)(in_day / 3600L);
    civil_of((long)(seconds / DAY_SECONDS), tm);
    tm[8] = 0;
}

/* 時間帯でずらす分の最小 (msvcrt の _MIN_LOCAL_TIME、-12 時間)。 */
#define LOCAL_MIN (-43200L)

/* msvcrt の gmtime と同じ: 1970 年 1 月 1 日からの秒 (time_t) の UTC の欄を、スレッドごとの置き場に書いて
 * 返す。localtime と置き場を分け合い、次の呼び出しが上書きする。timer の NULL は引数の誤り。-43200 秒より前は
 * 知らせを出さずに NULL と EINVAL。
 * -43200 秒から -1 秒は 1970 年 1 月 1 日 (木曜、年の中の 0 日目) のまま、時・分・秒を 0 へ向けて切り捨てた
 * 割り算で負にする (Windows 実機: -1 秒は 0 時 0 分 -1 秒)。 */
int *gmtime(const stamp *timer) {
    int *tm = thread_data()->calendar;
    stamp value;
    if (timer == NULL) {
        invalid_parameter();
        return NULL;
    }
    value = *timer;
    if (value < LOCAL_MIN) {
        set_errno(EINVAL);
        return NULL;
    }
    if (value < 0L) {
        tm[2] = (int)(value / 3600L);
        tm[1] = (int)(value % 3600L / 60L);
        tm[0] = (int)(value % 60L);
        civil_of(0L, tm);
        tm[8] = 0;
        return tm;
    }
    if (value > TIME_MAX) {
        CrtUnsupported("gmtime", "time_t の最後より後の時刻");
        return NULL;
    }
    calendar_of(value, tm);
    return tm;
}

/* msvcrt の localtime と同じ: GetTimeZoneInformation の時間帯 (Bias と StandardBias、分) だけずらした gmtime。
 * 夏時間の規則の無い時間帯だけを扱う (sake のホストは規則を持たない)。負の時刻は NULL。 */
int *localtime(const stamp *timer) {
    TIME_ZONE_INFORMATION zone;
    long bias;
    stamp value = *timer;
    if (value < 0L) {
        return NULL;
    }
    if (getenv("TZ") != NULL) {
        CrtUnsupported("localtime", "環境変数 TZ の時間帯");
        return NULL;
    }
    GetTimeZoneInformation(&zone);
    if (zone.daylight_date.month != 0 && zone.daylight_bias != 0) {
        CrtUnsupported("localtime", "夏時間の規則のある時間帯");
        return NULL;
    }
    /* msvcrt は 1970 年の 3 日目まで と time_t の最後の 3 日の地方時を、UTC の欄を一つずつずらして作る。
     * その形 (年や日の繰り下がり) は Windows で測っていないので止める。 */
    if (value <= 3L * DAY_SECONDS || value >= TIME_MAX - 3L * DAY_SECONDS) {
        CrtUnsupported("localtime", "1970 年の 3 日目まで と time_t の最後の 3 日の時刻");
        return NULL;
    }
    bias = (zone.bias + zone.standard_bias) * 60L;
    return gmtime(&(stamp){value - bias});
}
