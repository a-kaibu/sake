/*
 * イベントログへ書く側の縦断シナリオ (advapi32 の RegisterEventSource・ReportEvent・DeregisterEventSource の A 版と W 版)。
 * 返すハンドルが NULL でないかと最後のエラー、報告の答えと最後のエラーを書く。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned short WORD;

IMPORT HANDLE WINAPI RegisterEventSourceA(const char *server, const char *source);
IMPORT HANDLE WINAPI RegisterEventSourceW(const WCHAR *server, const WCHAR *source);
IMPORT BOOL WINAPI ReportEventA(HANDLE log, WORD type, WORD category, DWORD id, void *sid, WORD count, DWORD size, const char **strings, void *data);
IMPORT BOOL WINAPI ReportEventW(HANDLE log, WORD type, WORD category, DWORD id, void *sid, WORD count, DWORD size, const WCHAR **strings, void *data);
IMPORT BOOL WINAPI DeregisterEventSource(HANDLE log);

#define MARK 1234u

static char longer[70000];
static const char *one[2];
static const WCHAR *wide_one[2];
static unsigned char blob[70000];
static const char *many[300];
static WCHAR wider[70000];

static void told(const char *label, DWORD ok) {
    DWORD error = GetLastError();
    put(label);
    put("=");
    put_hex(ok);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static HANDLE open_a(const char *label, const char *server, const char *source) {
    HANDLE log;
    SetLastError(MARK);
    log = RegisterEventSourceA(server, source);
    told(label, log != NULL);
    return log;
}

static void report(const char *label, HANDLE log, WORD type, WORD count, DWORD size, const char **strings, void *data) {
    SetLastError(MARK);
    told(label, (DWORD)ReportEventA(log, type, 0, 0x100, NULL, count, size, strings, data));
}

static DWORD tell_length(const char *label, DWORD length) {
    put(label);
    put_hex(length);
    return length;
}

/* `length` 字の文字列一つの報告。`wide` なら W 版。 */
static DWORD report_long(HANDLE log, int wide, DWORD length, DWORD size) {
    DWORD ok;
    longer[length] = 0;
    wider[length] = 0;
    one[0] = longer;
    wide_one[0] = wider;
    SetLastError(MARK);
    ok = wide ? (DWORD)ReportEventW(log, 4, 0, 0x100, NULL, 1, size, wide_one, blob)
              : (DWORD)ReportEventA(log, 4, 0, 0x100, NULL, 1, size, one, blob);
    longer[length] = 'x';
    wider[length] = 'x';
    return ok;
}

/* 成る一番長い文字列の字数。 */
static DWORD longest(HANDLE log, int wide) {
    DWORD low = 31840;
    DWORD high = 32766;
    while (high - low > 1) {
        DWORD middle = (low + high) / 2;
        if (report_long(log, wide, middle, 0)) {
            low = middle;
        } else {
            high = middle;
        }
    }
    return low;
}

static void lengths(HANDLE log) {
    static const DWORD tried[] = {31840, 32000, 32765, 32768, 32769, 39999, 65534, 65535, 65536, 65537, 69999};
    DWORD i;
    int wide;
    for (i = 0; i < 69999; i++) {
        longer[i] = 'x';
        wider[i] = 'x';
    }
    for (wide = 0; wide < 2; wide++) {
        tell_length(wide ? "longest_w=" : "longest_a=", longest(log, wide));
        put("\r\n");
        for (i = 0; i < sizeof(tried) / sizeof(tried[0]); i++) {
            DWORD ok;
            tell_length(wide ? "w." : "a.", tried[i]);
            ok = report_long(log, wide, tried[i], 0);
            told("", ok);
            tell_length(wide ? "w_null_log." : "a_null_log.", tried[i]);
            ok = report_long(NULL, wide, tried[i], 0);
            told("", ok);
        }
    }
    for (i = 0; i < 4; i++) {
        many[i] = longer;
    }
    longer[31000] = 0;
    SetLastError(MARK);
    told("two_long", (DWORD)ReportEventA(log, 4, 0, 0x100, NULL, 2, 0, many, NULL));
    SetLastError(MARK);
    told("four_long", (DWORD)ReportEventA(log, 4, 0, 0x100, NULL, 4, 0, many, NULL));
    longer[31000] = 'x';
    told("long_and_data", report_long(log, 0, 31000, 61440));
}

void entry(void) {
    static const WCHAR name_w[] = {'s', 'a', 'k', 'e', '-', 'p', 'r', 'o', 'b', 'e', 0};
    static const WCHAR text_w[] = {'h', 'i', 0};
    HANDLE log, other, wide;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("eventsrc: start\r\n");
    one[0] = "sake probe";
    one[1] = NULL;
    wide_one[0] = text_w;
    wide_one[1] = NULL;
    log = open_a("a", NULL, "sake-probe");
    other = open_a("again", NULL, "sake-probe");
    put("distinct=");
    put_hex((DWORD)(log != other));
    put("\r\n");
    open_a("application", NULL, "Application");
    open_a("empty_server", "", "sake-probe");
    open_a("empty_source", NULL, "");
    open_a("null_source", NULL, NULL);
    SetLastError(MARK);
    wide = RegisterEventSourceW(NULL, name_w);
    told("w", wide != NULL);
    report("info", log, 4, 1, 0, one, NULL);
    report("success", log, 0, 1, 0, one, NULL);
    report("error", log, 1, 1, 0, one, NULL);
    report("warning", log, 2, 1, 0, one, NULL);
    report("audit_ok", log, 8, 1, 0, one, NULL);
    report("audit_fail", log, 16, 1, 0, one, NULL);
    report("type3", log, 3, 1, 0, one, NULL);
    report("type32", log, 32, 1, 0, one, NULL);
    report("no_strings", log, 4, 0, 0, NULL, NULL);
    report("null_strings", log, 4, 1, 0, NULL, NULL);
    report("null_string", log, 4, 2, 0, one, NULL);
    report("raw", log, 4, 0, 16, NULL, blob);
    report("raw_null", log, 4, 0, 16, NULL, NULL);
    report("raw_size0", log, 4, 0, 0, NULL, blob);
    report("raw_61440", log, 4, 0, 61440, NULL, blob);
    report("raw_61441", log, 4, 0, 61441, NULL, blob);
    for (i = 0; i < 31839; i++) {
        longer[i] = 'x';
    }
    longer[31839] = 0;
    one[0] = longer;
    report("chars_31839", log, 4, 1, 0, one, NULL);
    longer[31839] = 'x';
    longer[31840] = 0;
    report("chars_31840", log, 4, 1, 0, one, NULL);
    one[0] = "sake probe";
    SetLastError(MARK);
    told("report_w", (DWORD)ReportEventW(wide, 4, 0, 0x100, NULL, 1, 0, wide_one, NULL));
    report("null_log", NULL, 4, 1, 0, one, NULL);
    for (i = 0; i < 40; i++) {
        SetLastError(MARK);
        put("type.");
        put_hex(i);
        told("", (DWORD)ReportEventA(log, (WORD)i, 0, 0x100, NULL, 0, 0, NULL, NULL));
    }
    report("type_ffff", log, 0xFFFF, 0, 0, NULL, NULL);
    report("type_104", log, 0x104, 0, 0, NULL, NULL);
    report("null_log_type3", NULL, 3, 0, 0, NULL, NULL);
    report("null_log_raw_null", NULL, 4, 0, 16, NULL, NULL);
    report("null_log_strings", NULL, 4, 1, 0, NULL, NULL);
    report("type3_raw_null", log, 3, 0, 16, NULL, NULL);
    report("type3_strings", log, 3, 1, 0, NULL, NULL);
    report("strings_raw_null", log, 4, 1, 16, NULL, NULL);
    report("strings_raw_big", log, 4, 1, 61441, NULL, blob);
    report("raw_null_big", log, 4, 0, 61441, NULL, NULL);
    report("count0_strings", log, 4, 0, 0, one, NULL);
    for (i = 0; i < 300; i++) {
        many[i] = "x";
    }
    report("count256", log, 4, 256, 0, many, NULL);
    report("count257", log, 4, 257, 0, many, NULL);
    report("count300", log, 4, 300, 0, many, NULL);
    lengths(log);
    one[0] = "sake probe";
    SetLastError(MARK);
    told("close", (DWORD)DeregisterEventSource(log));
    SetLastError(MARK);
    told("close_other", (DWORD)DeregisterEventSource(other));
    SetLastError(MARK);
    told("close_w", (DWORD)DeregisterEventSource(wide));
    SetLastError(MARK);
    told("close_null", (DWORD)DeregisterEventSource(NULL));
    put("closed_again:\r\n");
    SetLastError(MARK);
    told("close_twice", (DWORD)DeregisterEventSource(log));
    put("eventsrc: exit\r\n");
    ExitProcess(42);
}
