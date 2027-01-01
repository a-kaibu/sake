#include "out.h"

/* msvcrt の mktime・difftime・clock・asctime・ctime・_strdate・_strtime と広い字の形。時間帯で変わらないように、
 * time_t は GetTimeZoneInformation の Bias を引いて書き、ctime には Bias を足した時刻を渡す。 */

struct tm {
    int sec, min, hour, mday, mon, year, wday, yday, isdst;
};
#ifdef _WIN64
typedef long long stamp;
#else
typedef long stamp;
#endif
IMPORT stamp __cdecl mktime(struct tm *tm);
IMPORT double __cdecl difftime(stamp later, stamp earlier);
IMPORT long __cdecl clock(void);
IMPORT char *__cdecl asctime(const struct tm *tm);
IMPORT char *__cdecl ctime(const stamp *timer);
IMPORT unsigned short *__cdecl _wasctime(const struct tm *tm);
IMPORT unsigned short *__cdecl _wctime(const stamp *timer);
IMPORT char *__cdecl _strdate(char *to);
IMPORT char *__cdecl _strtime(char *to);
IMPORT unsigned short *__cdecl _wstrdate(unsigned short *to);
IMPORT unsigned short *__cdecl _wstrtime(unsigned short *to);
IMPORT int *__cdecl _errno(void);

IMPORT void WINAPI Sleep(DWORD milliseconds);
int _fltused = 1;

static long bias_seconds;

static void text_of(const char *name, const char *text) {
    char shown[40];
    int at = 0;
    while (text != NULL && text[at] != 0 && at < 38) {
        shown[at] = text[at] == '\n' ? '$' : text[at];
        at++;
    }
    shown[at] = 0;
    put(name);
    put(" errno=");
    put_hex((DWORD)*_errno());
    put(text == NULL ? " NULL" : " [");
    put(shown);
    put(text == NULL ? "\r\n" : "]\r\n");
}

static void wide_text_of(const char *name, const unsigned short *units) {
    char text[40];
    int at = 0;
    while (units != NULL && units[at] != 0 && at < 38) {
        text[at] = (char)units[at];
        at++;
    }
    text[at] = 0;
    text_of(name, units == NULL ? NULL : text);
}

static void made(int year, int mon, int mday, int hour, int min, int sec) {
    struct tm tm = {0, 0, 0, 0, 0, 0, 99, 999, 0};
    const int *fields = &tm.sec;
    stamp value;
    int at;
    tm.sec = sec;
    tm.min = min;
    tm.hour = hour;
    tm.mday = mday;
    tm.mon = mon;
    tm.year = year;
    *_errno() = 0;
    value = mktime(&tm);
    line("time", value == -1 ? 0xFFFFFFFFu : (DWORD)(value - bias_seconds));
    line("  errno", (DWORD)*_errno());
    for (at = 0; at < 9; at++) {
        line("  field", (DWORD)fields[at]);
    }
}

static void spelled(int year, int mon, int mday, int hour, int min, int sec, int wday) {
    struct tm tm = {0, 0, 0, 0, 0, 0, 0, 0, 0};
    tm.sec = sec;
    tm.min = min;
    tm.hour = hour;
    tm.mday = mday;
    tm.mon = mon;
    tm.year = year;
    tm.wday = wday;
    *_errno() = 0;
    text_of("asctime", asctime(&tm));
    *_errno() = 0;
    wide_text_of("_wasctime", _wasctime(&tm));
}

/* 区切りの字の位置と、残りが数字かを見る。 */
static int shaped(const char *text, char between) {
    int at;
    for (at = 0; at < 8; at++) {
        if (at == 2 || at == 5 ? text[at] != between : text[at] < '0' || text[at] > '9') {
            return 0;
        }
    }
    return text[8] == 0;
}

static void gap(const char *name, stamp later, stamp earlier) {
    *_errno() = 0;
    line(name, (DWORD)(int)difftime(later, earlier));
    line("  errno", (DWORD)*_errno());
}

void entry(void) {
    TIME_ZONE_INFORMATION zone;
    char text[16];
    unsigned short units[16];
    stamp value;
    long first;
    long second;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GetTimeZoneInformation(&zone);
    bias_seconds = zone.bias * 60;
    put("mktime\r\n");
    made(100, 0, 1, 0, 0, 0);
    made(124, 1, 29, 12, 34, 56);
    made(123, 1, 29, 25, 61, 61);
    made(100, 14, 0, -1, -1, -1);
    made(100, -1, 1, 0, 0, 0);
    made(100, -25, 40, 0, 0, 100000);
    made(137, 11, 31, 0, 0, 0);
    made(68, 0, 1, 0, 0, 0);
    made(200, 0, 1, 0, 0, 0);
    made(1200, 0, 1, 0, 0, 0);
    made(70, 0, 1, -100, 0, 0);
    put("asctime\r\n");
    spelled(80, 0, 2, 2, 3, 55, 3);
    spelled(0, 11, 31, 23, 59, 59, 0);
    spelled(8099, 11, 31, 0, 0, 0, 6);
    spelled(80, 0, 2, 2, 3, 60, 3);
    spelled(80, 0, 0, 2, 3, 0, 3);
    spelled(80, 12, 2, 2, 3, 0, 3);
    spelled(80, 0, 2, 2, 3, 0, 7);
    spelled(-1, 0, 2, 2, 3, 0, 3);
    *_errno() = 0;
    text_of("asctime null", asctime(NULL));
    put("ctime\r\n");
    value = (stamp)951827696 + bias_seconds;
    *_errno() = 0;
    text_of("ctime", ctime(&value));
    *_errno() = 0;
    wide_text_of("_wctime", _wctime(&value));
    value = -1000000;
    *_errno() = 0;
    text_of("ctime negative", ctime(&value));
    *_errno() = 0;
    text_of("ctime null", ctime(NULL));
    put("difftime\r\n");
    gap("a", 1000, 10);
    gap("b", 10, 1000);
    gap("c", 0x7FFFFFFF, 0);
    gap("d", 10, -2);
    gap("e", -2, 10);
    gap("f", -2, -1);
    put("clock\r\n");
    first = clock();
    Sleep(100);
    second = clock();
    line("soon", first >= 0 && first < 30000);
    line("advanced", second - first >= 80 && second - first < 30000);
    put("now\r\n");
    line("date", _strdate(text) == text && shaped(text, '/'));
    line("time", _strtime(text) == text && shaped(text, ':'));
    line("wide date", _wstrdate(units) == units && units[2] == '/' && units[8] == 0);
    line("wide time", _wstrtime(units) == units && units[2] == ':' && units[8] == 0);
    ExitProcess(42);
}
