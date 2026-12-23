/*
 * 時差の決まりを渡した世界時と現地の時刻の間の変換の縦断シナリオ (kernel32 の SystemTimeToTzSpecificLocalTime・
 * TzSpecificLocalTimeToSystemTime・GetTimeZoneInformationForYear・GetDynamicTimeZoneInformation・GetSystemTimePreciseAsFileTime)。
 *
 * - 決まり: 夏時間の無いもの、北半球 (3 月と 11 月の第何日曜)、南半球 (年をまたぐ)、年の入った一度きりの日付、曜日と週の端、
 *   標準の時差や夏の時差のあるもの、片方の月だけのもの、同じ月、範囲の外のもの。
 * - 時刻: 切り替えの前後 1 秒、無い時刻と二度ある時刻、年の始まりと終わり、範囲の外のもの、読めない曜日。
 *
 * 実行する機械の時差は書かない。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned short WORD16;

typedef struct {
    WORD16 year;
    WORD16 month;
    WORD16 weekday;
    WORD16 day;
    WORD16 hour;
    WORD16 minute;
    WORD16 second;
    WORD16 milliseconds;
} MOMENT;

typedef struct {
    int bias;
    WORD16 standard_name[32];
    MOMENT standard;
    int standard_bias;
    WORD16 daylight_name[32];
    MOMENT daylight;
    int daylight_bias;
} ZONE;

typedef struct {
    ZONE zone;
    WORD16 key[128];
    BOOL fixed;
} DYNAMIC;

IMPORT BOOL WINAPI SystemTimeToTzSpecificLocalTime(const ZONE *zone, const MOMENT *universal, MOMENT *local);
IMPORT BOOL WINAPI TzSpecificLocalTimeToSystemTime(const ZONE *zone, const MOMENT *local, MOMENT *universal);
IMPORT BOOL WINAPI GetTimeZoneInformationForYear(WORD16 year, const DYNAMIC *zone, ZONE *out);
IMPORT DWORD WINAPI GetDynamicTimeZoneInformation(DYNAMIC *out);
IMPORT void WINAPI GetSystemTimePreciseAsFileTime(unsigned long long *out);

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

static const struct {
    const char *name;
    int bias;
    MOMENT standard;
    int standard_bias;
    MOMENT daylight;
    int daylight_bias;
} RULES[] = {
    {"none", -540, {0}, 0, {0}, 0},
    {"none.biased", 60, {0}, -15, {0}, -60},
    {"north", 480, {0, 11, 0, 1, 2, 0, 0, 0}, 0, {0, 3, 0, 2, 2, 0, 0, 0}, -60},
    {"north.last", 0, {0, 10, 0, 5, 2, 0, 0, 0}, 0, {0, 3, 0, 5, 1, 0, 0, 0}, -60},
    {"north.biased", 0, {0, 10, 0, 5, 2, 0, 0, 0}, 30, {0, 3, 0, 5, 1, 0, 0, 0}, -90},
    {"south", -600, {0, 4, 0, 1, 3, 0, 0, 0}, 0, {0, 10, 0, 1, 2, 0, 0, 0}, -60},
    {"absolute", 0, {2026, 10, 0, 20, 2, 0, 0, 0}, 0, {2026, 3, 0, 15, 1, 0, 0, 0}, -60},
    {"absolute.other", 0, {2025, 10, 0, 20, 2, 0, 0, 0}, 0, {2025, 3, 0, 15, 1, 0, 0, 0}, -60},
    {"midnight", 0, {0, 10, 6, 5, 23, 59, 59, 999}, 0, {0, 3, 4, 5, 0, 0, 0, 0}, -60},
    {"only_standard", 0, {0, 10, 0, 5, 2, 0, 0, 0}, 0, {0}, -60},
    {"only_daylight", 0, {0}, 0, {0, 3, 0, 5, 1, 0, 0, 0}, -60},
    {"same_month", 0, {0, 3, 0, 4, 2, 0, 0, 0}, 0, {0, 3, 0, 1, 1, 0, 0, 0}, -60},
    {"bad_week", 0, {0, 10, 0, 6, 2, 0, 0, 0}, 0, {0, 3, 0, 5, 1, 0, 0, 0}, -60},
    {"bad_month", 0, {0, 13, 0, 1, 2, 0, 0, 0}, 0, {0, 3, 0, 5, 1, 0, 0, 0}, -60},
    {"bad_weekday", 0, {0, 10, 7, 1, 2, 0, 0, 0}, 0, {0, 3, 0, 5, 1, 0, 0, 0}, -60},
    {"huge", 100000000, {0}, 0, {0}, 0},
};

static const MOMENT TIMES[] = {
    {2026, 1, 9, 1, 0, 0, 0, 0}, {2026, 3, 0, 8, 1, 59, 59, 999}, {2026, 3, 0, 8, 2, 0, 0, 0}, {2026, 3, 0, 8, 2, 59, 59, 999}, {2026, 3, 0, 8, 3, 0, 0, 0}, {2026, 3, 0, 8, 9, 59, 59, 999}, {2026, 3, 0, 8, 10, 0, 0, 0},
    {2026, 3, 0, 29, 0, 59, 59, 999}, {2026, 3, 0, 29, 1, 0, 0, 0}, {2026, 3, 0, 29, 1, 30, 0, 0}, {2026, 3, 0, 29, 2, 0, 0, 0}, {2026, 4, 0, 4, 15, 59, 59, 999}, {2026, 4, 0, 4, 16, 0, 0, 0}, {2026, 4, 0, 5, 1, 59, 59, 999},
    {2026, 4, 0, 5, 2, 0, 0, 0}, {2026, 4, 0, 5, 2, 59, 59, 999}, {2026, 4, 0, 5, 3, 0, 0, 0}, {2026, 7, 0, 1, 12, 0, 0, 0}, {2026, 10, 0, 3, 15, 59, 59, 999}, {2026, 10, 0, 3, 16, 0, 0, 0}, {2026, 10, 0, 4, 1, 59, 59, 0},
    {2026, 10, 0, 4, 2, 0, 0, 0}, {2026, 10, 0, 4, 2, 30, 0, 0}, {2026, 10, 0, 4, 3, 0, 0, 0}, {2026, 10, 0, 25, 0, 59, 59, 999}, {2026, 10, 0, 25, 1, 0, 0, 0}, {2026, 10, 0, 25, 1, 30, 0, 0}, {2026, 10, 0, 25, 2, 0, 0, 0},
    {2026, 10, 0, 31, 22, 59, 59, 999}, {2026, 10, 0, 31, 23, 0, 0, 0}, {2026, 10, 0, 31, 23, 59, 59, 999}, {2026, 11, 0, 1, 0, 59, 59, 999}, {2026, 11, 0, 1, 1, 0, 0, 0}, {2026, 11, 0, 1, 1, 30, 0, 0},
    {2026, 11, 0, 1, 2, 0, 0, 0}, {2026, 11, 0, 1, 8, 59, 59, 999}, {2026, 11, 0, 1, 9, 0, 0, 0}, {2026, 12, 0, 31, 23, 59, 59, 999}, {2024, 2, 0, 29, 23, 30, 0, 1}, {1601, 1, 0, 1, 0, 0, 0, 0}, {30827, 12, 0, 31, 23, 59, 59, 999},
    {2023, 2, 0, 29, 0, 0, 0, 0}, {2026, 13, 0, 1, 0, 0, 0, 0}, {2026, 1, 0, 1, 24, 0, 0, 0},
};

static void put_moment(const MOMENT *moment) {
    put(" ");
    put_hex(((DWORD)moment->year << 16) | ((DWORD)moment->month << 8) | moment->weekday);
    put(":");
    put_hex(((DWORD)moment->day << 16) | ((DWORD)moment->hour << 8) | moment->minute);
    put(":");
    put_hex(((DWORD)moment->second << 16) | moment->milliseconds);
}

static void convert(const char *name, const ZONE *zone, BOOL back, const MOMENT *from) {
    MOMENT to = {0xAAAA, 0xAAAA, 0xAAAA, 0xAAAA, 0xAAAA, 0xAAAA, 0xAAAA, 0xAAAA};
    DWORD result;
    DWORD error;
    SetLastError(MARK);
    result = (DWORD)(back ? TzSpecificLocalTimeToSystemTime(zone, from, &to) : SystemTimeToTzSpecificLocalTime(zone, from, &to));
    error = GetLastError();
    put(name);
    put(back ? " to_utc" : " to_local");
    put_moment(from);
    put(" ->");
    if (result != 0) {
        put_moment(&to);
    } else {
        put(to.year == 0xAAAA && to.milliseconds == 0xAAAA ? " kept" : " written");
    }
    if (error != MARK || result != 1) {
        put_value(" result", result);
        put_value(" error", error);
    }
    put("\r\n");
}

static void rules(void) {
    static ZONE zone;
    static DYNAMIC dynamic;
    static ZONE yearly;
    DWORD i;
    DWORD k;
    MOMENT from;
    for (i = 0; i < sizeof RULES / sizeof RULES[0]; i++) {
        zone.bias = RULES[i].bias;
        zone.standard = RULES[i].standard;
        zone.standard_bias = RULES[i].standard_bias;
        zone.daylight = RULES[i].daylight;
        zone.daylight_bias = RULES[i].daylight_bias;
        for (k = 0; k < sizeof TIMES / sizeof TIMES[0]; k++) {
            convert(RULES[i].name, &zone, FALSE, &TIMES[k]);
            convert(RULES[i].name, &zone, TRUE, &TIMES[k]);
        }
        /* 名前の無い決まりを渡した、その年の決まり。 */
        dynamic.zone = zone;
        yearly.bias = 77;
        SetLastError(MARK);
        put(RULES[i].name);
        answer(" for_year", (DWORD)GetTimeZoneInformationForYear(2026, &dynamic, &yearly));
        put_value(" bias", (DWORD)yearly.bias);
        put_moment(&yearly.standard);
        put_moment(&yearly.daylight);
        put("\r\n");
    }
    /* 入力と出力が同じ番地。 */
    from = TIMES[17];
    zone.bias = -90;
    SetLastError(MARK);
    answer("same_buffer", (DWORD)SystemTimeToTzSpecificLocalTime(&zone, &from, &from));
    put_moment(&from);
    put("\r\n");
}

/* 夏時間の無い地域の鍵の名前の決まりと、鍵の名前の大文字と小文字、無い鍵。 */
static void keyed(void) {
    static const char *const KEYS[] = {
        "UTC+13", "UTC+12", "Central Pacific Standard Time", "E. Australia Standard Time", "AUS Central Standard Time", "Tokyo Standard Time", "Singapore Standard Time", "SE Asia Standard Time", "Myanmar Standard Time", "Nepal Standard Time",
        "India Standard Time", "West Asia Standard Time", "Afghanistan Standard Time", "Arabian Standard Time", "Arab Standard Time", "South Africa Standard Time", "W. Central Africa Standard Time", "UTC", "Cape Verde Standard Time", "UTC-02",
        "SA Eastern Standard Time", "SA Western Standard Time", "SA Pacific Standard Time", "US Mountain Standard Time", "Hawaiian Standard Time", "tokyo STANDARD time", "Tokyo Standard Time", "Tokyo Standard Time", "TOKYO Standard Time", "UTC+13",
    };
    static const WORD16 YEARS[] = {2026, 1990, 0, 60000};
    static DYNAMIC dynamic;
    static ZONE yearly;
    DWORD i;
    DWORD k;
    for (i = 0; i < sizeof KEYS / sizeof KEYS[0]; i++) {
        for (k = 0; KEYS[i][k] != 0; k++) {
            dynamic.key[k] = (unsigned char)KEYS[i][k];
        }
        dynamic.key[k] = 0;
        put("keyed [");
        put(KEYS[i]);
        put("]");
        for (k = 0; k < sizeof YEARS / sizeof YEARS[0]; k++) {
            yearly.bias = 77;
            SetLastError(MARK);
            answer(" result", (DWORD)GetTimeZoneInformationForYear(YEARS[k], &dynamic, &yearly));
            put_value(" bias", (DWORD)yearly.bias);
            put_value(" months", (DWORD)yearly.standard.month << 16 | yearly.daylight.month);
        }
        put("\r\n");
    }
}

/* この機械の時差は書かず、関数どうしの関係だけを書く。 */
static void machine(void) {
    static TIME_ZONE_INFORMATION plain;
    static ZONE yearly;
    static DYNAMIC dynamic;
    unsigned long long coarse;
    unsigned long long fine;
    DWORD kind = GetTimeZoneInformation(&plain);
    DWORD i;
    BOOL same = TRUE;
    SetLastError(MARK);
    i = GetDynamicTimeZoneInformation(&dynamic);
    put_value("dynamic same_kind", i == kind);
    put_value(" error", GetLastError());
    for (i = 0; i < sizeof plain / 4; i++) {
        same = same && ((DWORD *)&plain)[i] == ((DWORD *)&dynamic.zone)[i];
    }
    put_value(" same_zone", (DWORD)same);
    /* 鍵の名前があればその地域の決まりを読め、時差が同じ。名前の無い独自の時差なら読めない。 */
    put_value(" key_agrees", GetTimeZoneInformationForYear(2026, &dynamic, &yearly) ? dynamic.key[0] != 0 && yearly.bias == dynamic.zone.bias : dynamic.key[0] == 0);
    /* 名前の無い独自の時差でだけ、夏時間を使わない旗が立つ。 */
    put_value(" fixed_agrees", (DWORD)dynamic.fixed == (dynamic.key[0] == 0));
    SetLastError(MARK);
    answer(" for_year", (DWORD)GetTimeZoneInformationForYear(2026, NULL, &yearly));
    put_value(" same_bias", yearly.bias == dynamic.zone.bias);
    put("\r\n");
    GetSystemTimeAsFileTime(&coarse);
    SetLastError(MARK);
    GetSystemTimePreciseAsFileTime(&fine);
    put_value("precise error", GetLastError());
    put_value(" not_before", fine >= coarse);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("zones: start\r\n");
    rules();
    keyed();
    machine();
    put("zones: end\r\n");
    ExitProcess(42);
}
