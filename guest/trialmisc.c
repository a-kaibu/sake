/*
 * 体験版が起動で呼ぶ小さな関数を問うゲスト。
 *
 * - IsDebuggerPresent (デバッガ無しで動かす)。
 * - GetDriveTypeA: C: の根の書き方、根でないパス、NULL、空、無いドライブ (Q:。CD を探すゲームは a: から z: を問う)。
 * - lstrcmpiA: 大文字と小文字、記号、長さ違い、NULL。
 * - SystemTimeToFileTime: 普通の日時、範囲の端、無効な月・日・時刻 (曜日は使わない)。
 * - OpenMutexA: Local\ と Global\ の名前空間と、名前空間の無い名前。
 * - wsprintfA: 幅・精度・符号・0 埋め・16 進・文字・文字列 (NULL を含む)。
 * - FormatMessageA: システムのメッセージ (FROM_SYSTEM と IGNORE_INSERTS、Delphi の SysErrorMessage の旗) の文と長さ、
 *   無い番号、入れ物が足りないとき。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WORD;
typedef unsigned int UINT;

typedef struct {
    WORD year, month, day_of_week, day, hour, minute, second, milliseconds;
} SystemTime;

typedef struct {
    DWORD low, high;
} FileTime;

IMPORT BOOL WINAPI IsDebuggerPresent(void);
IMPORT UINT WINAPI GetDriveTypeA(LPCSTR root);
IMPORT int WINAPI lstrcmpiA(LPCSTR a, LPCSTR b);
IMPORT BOOL WINAPI SystemTimeToFileTime(const SystemTime *time, FileTime *file);
IMPORT HANDLE WINAPI CreateMutexA(void *attributes, BOOL owned, LPCSTR name);
IMPORT HANDLE WINAPI OpenMutexA(DWORD access, BOOL inherit, LPCSTR name);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT int __cdecl wsprintfA(char *out, const char *format, ...);
IMPORT DWORD WINAPI FormatMessageA(DWORD flags, const void *source, DWORD id, DWORD language, char *buffer, DWORD size, void *arguments);

#define MARK 1234u
#define SYNCHRONIZE 0x00100000u

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void drive(const char *name, LPCSTR root) {
    SetLastError(MARK);
    result(name, GetDriveTypeA(root));
}

static void compare(const char *name, LPCSTR a, LPCSTR b) {
    SetLastError(MARK);
    result(name, (DWORD)lstrcmpiA(a, b));
}

static void file_time(const char *name, WORD year, WORD month, WORD day, WORD hour, WORD minute, WORD second, WORD milliseconds) {
    SystemTime time;
    FileTime file;
    BOOL got;
    time.year = year;
    time.month = month;
    time.day_of_week = 6;
    time.day = day;
    time.hour = hour;
    time.minute = minute;
    time.second = second;
    time.milliseconds = milliseconds;
    file.low = 0xCCCCCCCCu;
    file.high = 0xCCCCCCCCu;
    SetLastError(MARK);
    got = SystemTimeToFileTime(&time, &file);
    result(name, (DWORD)got);
    put(name);
    put(".high=");
    put_hex(file.high);
    put(" low=");
    put_hex(file.low);
    put("\r\n");
}

static void open_mutex(const char *name, LPCSTR text) {
    HANDLE handle;
    SetLastError(MARK);
    handle = OpenMutexA(SYNCHRONIZE, FALSE, text);
    result(name, handle != NULL);
    if (handle != NULL) {
        CloseHandle(handle);
    }
}

static void message(const char *name, DWORD flags, DWORD id, DWORD size) {
    char text[512];
    DWORD n;
    text[0] = 'Z';
    text[1] = 0;
    SetLastError(MARK);
    n = FormatMessageA(flags, NULL, id, 0, text, size, NULL);
    result(name, n);
    put(name);
    put(".text=[");
    if (n != 0) {
        put(text);
    } else {
        put(text[0] == 'Z' ? "untouched" : "changed");
    }
    put("]\r\n");
}

static void printed(const char *name, int count, const char *text) {
    put(name);
    put(" count=");
    put_hex((DWORD)count);
    put(" text=[");
    put(text);
    put("]\r\n");
}

void entry(void) {
    HANDLE mutex;
    char text[256];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("trialmisc: start\r\n");

    SetLastError(MARK);
    result("debugger", (DWORD)IsDebuggerPresent());

    drive("drive.root", "C:\\");
    drive("drive.lower", "c:\\");
    drive("drive.no_slash", "C:");
    drive("drive.forward", "C:/");
    drive("drive.dir", "C:\\Windows\\");
    drive("drive.dir_no_slash", "C:\\Windows");
    drive("drive.null", NULL);
    drive("drive.empty", "");
    drive("drive.backslash", "\\");
    drive("drive.absent", "Q:\\");
    drive("drive.absent_lower", "q:\\");
    drive("drive.absent_no_slash", "Q:");
    drive("drive.device", "\\\\?\\C:\\");

    compare("cmpi.same_case", "abc", "ABC");
    compare("cmpi.less", "abc", "abd");
    compare("cmpi.greater", "abd", "ABC");
    compare("cmpi.letters", "a", "B");
    compare("cmpi.empty", "", "");
    compare("cmpi.prefix", "a", "");
    compare("cmpi.prefix_rev", "", "a");
    compare("cmpi.longer", "abc", "ab");
    compare("cmpi.underscore", "_", "a");
    compare("cmpi.hyphen", "a-b", "ab");
    compare("cmpi.hyphen_rev", "ab", "a-b");
    compare("cmpi.digit", "1", "a");
    compare("cmpi.space", "a b", "ab");
    compare("cmpi.bracket", "[", "a");
    compare("cmpi.dot_ext", "FILE.DAT", "file.dat");
    compare("cmpi.null_left", NULL, "a");
    compare("cmpi.null_right", "a", NULL);
    compare("cmpi.null_both", NULL, NULL);

    file_time("time.plain", 2026, 1, 1, 0, 0, 0, 0);
    file_time("time.full", 2026, 12, 20, 23, 59, 59, 999);
    file_time("time.epoch", 1601, 1, 1, 0, 0, 0, 0);
    file_time("time.leap", 2024, 2, 29, 12, 0, 0, 0);
    file_time("time.not_leap", 2025, 2, 29, 12, 0, 0, 0);
    file_time("time.month_zero", 2026, 0, 1, 0, 0, 0, 0);
    file_time("time.month_13", 2026, 13, 1, 0, 0, 0, 0);
    file_time("time.day_zero", 2026, 1, 0, 0, 0, 0, 0);
    file_time("time.day_32", 2026, 1, 32, 0, 0, 0, 0);
    file_time("time.hour_24", 2026, 1, 1, 24, 0, 0, 0);
    file_time("time.minute_60", 2026, 1, 1, 0, 60, 0, 0);
    file_time("time.second_60", 2026, 1, 1, 0, 0, 60, 0);
    file_time("time.ms_1000", 2026, 1, 1, 0, 0, 0, 1000);
    file_time("time.year_1600", 1600, 12, 31, 23, 59, 59, 999);
    file_time("time.year_30827", 30827, 12, 31, 23, 59, 59, 999);
    file_time("time.year_30828", 30828, 1, 1, 0, 0, 0, 0);

    SetLastError(MARK);
    mutex = CreateMutexA(NULL, FALSE, "Local\\sake-trialmisc");
    result("mutex.create_local", mutex != NULL);
    open_mutex("mutex.local", "Local\\sake-trialmisc");
    open_mutex("mutex.plain", "sake-trialmisc");
    open_mutex("mutex.global", "Global\\sake-trialmisc");
    open_mutex("mutex.global_absent", "Global\\sake-trialmisc-absent");
    open_mutex("mutex.local_absent", "Local\\sake-trialmisc-absent");
    CloseHandle(mutex);

    printed("printf.int", wsprintfA(text, "%d|%i|%u", -12, 34, 0xFFFFFFFFu), text);
    printed("printf.width", wsprintfA(text, "[%5d][%-5d][%05d][%+d][% d]", 42, 42, 42, 42, 42), text);
    printed("printf.hex", wsprintfA(text, "%x|%X|%08lX|%#x|%#X|%lx", 0xBEEFu, 0xBEEFu, 0xABCu, 0x1Fu, 0x1Fu, 0xFFFFFFFFu), text);
    printed("printf.text", wsprintfA(text, "%s|%.3s|%6s|%-6s|%c|%%", "hello", "hello", "abc", "abc", 'Z'), text);
    printed("printf.null", wsprintfA(text, "[%s]", (const char *)NULL), text);
    printed("printf.long", wsprintfA(text, "%ld|%lu|%hd|%hu", -5L, 7UL, -3, 65535), text);
    printed("printf.unknown", wsprintfA(text, "[%q][%5]"), text);
    printed("printf.empty", wsprintfA(text, ""), text);

    message("message.success", 0x3200, 0, 256);
    message("message.not_found", 0x3200, 2, 256);
    message("message.path_not_found", 0x3200, 3, 256);
    message("message.denied", 0x3200, 5, 256);
    message("message.handle", 0x3200, 6, 256);
    message("message.memory", 0x3200, 8, 256);
    message("message.parameter", 0x3200, 0x57, 256);
    message("message.mod_not_found", 0x3200, 0x7e, 256);
    message("message.proc_not_found", 0x3200, 0x7f, 256);
    message("message.window_handle", 0x3200, 1400, 256);
    message("message.plain_flags", 0x1200, 2, 256);
    message("message.unknown", 0x3200, 0xFFFF, 256);
    message("message.small", 0x3200, 2, 8);

    put("trialmisc: end\r\n");
    ExitProcess(42);
}
