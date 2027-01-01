#include "out.h"

/* msvcrt の strftime・wcsftime: 全ての書式の字と '#'、範囲の外の欄、入れ物の大きさ。 */

struct tm {
    int sec, min, hour, mday, mon, year, wday, yday, isdst;
};
IMPORT SIZE_T __cdecl strftime(char *to, SIZE_T room, const char *format, const struct tm *tm);
IMPORT SIZE_T __cdecl wcsftime(unsigned short *to, SIZE_T room, const unsigned short *format, const struct tm *tm);
IMPORT int *__cdecl _errno(void);

static char text[128];

static void shown(SIZE_T count) {
    put_hex((DWORD)count);
    put(" errno=");
    put_hex((DWORD)*_errno());
    put(" [");
    put(text);
    put("]\r\n");
}

static void try_with(const char *format, const struct tm *tm, SIZE_T room) {
    text[0] = '?';
    text[1] = 0;
    *_errno() = 0;
    put(format);
    put(" ");
    shown(strftime(text, room, format, tm));
}

static void each_letter(const struct tm *tm, int plain) {
    static const char letters[] = "abcdefghijklmnopqrstuvwxyABCDEFGHIJKLMNOPQRSTUVWXY%0123456789 ";
    char format[4];
    int at;
    for (at = 0; letters[at] != 0; at++) {
        int length = 0;
        format[length++] = '%';
        if (plain) {
            format[length++] = '#';
        }
        format[length++] = letters[at];
        format[length] = 0;
        try_with(format, tm, sizeof(text));
    }
}

static void wide(const unsigned short *format, const struct tm *tm, SIZE_T room) {
    unsigned short units[64];
    SIZE_T count;
    SIZE_T at;
    units[0] = '?';
    units[1] = 0;
    *_errno() = 0;
    count = wcsftime(units, room, format, tm);
    for (at = 0; units[at] != 0; at++) {
        text[at] = (char)units[at];
    }
    text[at] = 0;
    put("wide ");
    shown(count);
}

/* %z と %Z は実行する機械の時間帯の名前なので、GetTimeZoneInformation の名前と同じかだけを書く。 */
static void zone_names(int daylight, const char *format, SIZE_T room) {
    TIME_ZONE_INFORMATION zone;
    struct tm at = {0, 0, 0, 1, 0, 100, 6, 0, 0};
    const unsigned short *name;
    SIZE_T count;
    SIZE_T units = 0;
    int same;
    at.isdst = daylight;
    GetTimeZoneInformation(&zone);
    name = daylight > 0 ? zone.daylight_name : zone.standard_name;
    *_errno() = 0;
    count = strftime(text, room, format, &at);
    while (units < 32 && name[units] != 0) {
        units++;
    }
    same = count == units && units != 0;
    while (same && units > 0) {
        units--;
        same = (unsigned char)text[units] == name[units];
    }
    line(format, (DWORD)same);
    line("  errno", (DWORD)*_errno());
}

/* 時間帯の名前の途中で入れ物が尽きる時。 */
static void zone_cut(void) {
    static const unsigned short format[] = {'a', 'b', '%', 'Z', 0};
    static const struct tm at = {0, 0, 0, 1, 0, 100, 6, 0, 0};
    unsigned short units[16];
    SIZE_T count;
    SIZE_T room;
    for (room = 3; room < 7; room++) {
        text[0] = '?';
        *_errno() = 0;
        count = strftime(text, room, "ab%Z", &at);
        line("narrow", (DWORD)count);
        line("  errno", (DWORD)*_errno());
        line("  first", (DWORD)(unsigned char)text[0]);
        units[0] = '?';
        *_errno() = 0;
        count = wcsftime(units, room, format, &at);
        line("wide", (DWORD)count);
        line("  errno", (DWORD)*_errno());
        line("  first", units[0]);
    }
}

void entry(void) {
    static const struct tm early = {5, 4, 3, 2, 0, 95, 1, 1, 0};
    static const struct tm late = {59, 59, 23, 31, 11, 8099, 0, 364, 0};
    static const struct tm first = {0, 0, 0, 1, 0, -1900, 0, 0, 0};
    static const struct tm noon = {59, 0, 12, 14, 2, 100, 2, 73, 0};
    static const unsigned short whole[] = {'%', 'c', '|', '%', '#', 'c', '|', 0x3042, 0};
    static const unsigned short bad[] = {'a', '%', 'Q', 'b', 0};
    static const char *const wrong[] = {"%a %A %w %U %W", "%b %B %m", "%d %x", "%H %I %p %X", "%M", "%S", "%j", "%y %Y", "%%", "%", "%x", "%#x", "%#c"};
    struct tm broken;
    struct tm leap = {0, 0, 0, 1, 0, 100, 6, 0, 0};
    int field;
    int at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("early\r\n");
    each_letter(&early, 0);
    put("early plain\r\n");
    each_letter(&early, 1);
    put("late\r\n");
    try_with("%c|%#c|%#x|%j|%y|%U|%W", &late, sizeof(text));
    put("first\r\n");
    try_with("%c|%#c|%y|%#y|%Y|%#Y|%I|%#I|%p", &first, sizeof(text));
    put("zone\r\n");
    zone_names(0, "%z", sizeof(text));
    zone_names(0, "%Z", sizeof(text));
    zone_names(1, "%Z", sizeof(text));
    zone_names(0, "%#z", sizeof(text));
    zone_cut();
    put("noon\r\n");
    try_with("%c|%I|%p|%S", &noon, sizeof(text));
    leap.sec = 60;
    try_with("%S", &leap, sizeof(text));
    try_with("%X", &leap, sizeof(text));
    put("rooms\r\n");
    for (at = 0; at < 8; at++) {
        try_with("ab%Y", &early, (SIZE_T)at);
    }
    try_with("ab%Q", &early, 2);
    try_with("ab%Q", &early, 3);
    try_with("", &early, 1);
    try_with("ab%#", &early, sizeof(text));
    put("fields\r\n");
    for (field = 0; field < 8; field++) {
        static const int outside[8][2] = {{-1, 62}, {-1, 60}, {-1, 24}, {0, 32}, {-1, 12}, {-1901, 8100}, {-1, 7}, {-1, 366}};
        int side;
        for (side = 0; side < 2; side++) {
            broken = early;
            ((int *)&broken)[field] = outside[field][side];
            put_hex((DWORD)field);
            put("\r\n");
            for (at = 0; at < 13; at++) {
                try_with(wrong[at], &broken, sizeof(text));
            }
        }
    }
    put("wide\r\n");
    wide(whole, &early, 64);
    wide(bad, &early, 64);
    wide(whole, &early, 5);
    ExitProcess(42);
}
