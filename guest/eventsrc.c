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

static char longer[40000];
static const char *one[2];
static const WCHAR *wide_one[2];
static unsigned char blob[70000];
static const char *many[300];
static WCHAR wider[40000];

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
    for (i = 0; i < 39999; i++) {
        longer[i] = 'x';
    }
    longer[39999] = 0;
    one[0] = longer;
    report("chars_39999", log, 4, 1, 0, one, NULL);
    longer[32766] = 0;
    report("chars_32766", log, 4, 1, 0, one, NULL);
    longer[32766] = 'x';
    longer[32767] = 0;
    report("chars_32767", log, 4, 1, 0, one, NULL);
    for (i = 0; i < 39999; i++) {
        wider[i] = 'x';
    }
    wide_one[0] = wider;
    wider[32766] = 0;
    SetLastError(MARK);
    told("wide_32766", (DWORD)ReportEventW(log, 4, 0, 0x100, NULL, 1, 0, wide_one, NULL));
    wider[32766] = 'x';
    wider[32767] = 0;
    SetLastError(MARK);
    told("wide_32767", (DWORD)ReportEventW(log, 4, 0, 0x100, NULL, 1, 0, wide_one, NULL));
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
