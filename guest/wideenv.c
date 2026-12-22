/*
 * 起動で環境を尋ねる W 版の関数の縦断シナリオ (kernel32 の GetEnvironmentVariableW・GetVersionExW・
 * GetCurrentDirectoryW・GetTempPathW・GetComputerNameW)。体験版 35b2 (Unity 5.6) の mono.dll と本体が使う。
 *
 * 各行の前に最後のエラーを 1234 にする。機械で違う名前そのものは書かず、A 版の答えとの関係を書く。
 *
 * - env.*: SetEnvironmentVariableA で入れた値を W で読む。名前の大文字と小文字、足りる・ちょうど・一つ足りない・大きさ 0 と
 *   NULL、無い変数、空の値、= を含む名前、空の名前、NULL の名前。
 * - version.*: OSVERSIONINFOW (276) と OSVERSIONINFOEXW (284)、他の大きさ (275・0)。書いた範囲。
 * - dir.*: 現在のディレクトリの長さと、足りない入れ物。
 * - temp.*: TMP を入れたときの名前と、足りない入れ物。
 * - computer.*: A 版と同じ名前か、足りない入れ物の答えと要る大きさ。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI SetEnvironmentVariableA(LPCSTR name, LPCSTR value);
IMPORT DWORD WINAPI GetEnvironmentVariableW(const WCHAR *name, WCHAR *buffer, DWORD size);
IMPORT BOOL WINAPI GetVersionExW(void *info);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *buffer);
IMPORT DWORD WINAPI GetCurrentDirectoryW(DWORD size, WCHAR *buffer);
IMPORT DWORD WINAPI GetTempPathW(DWORD size, WCHAR *buffer);
IMPORT BOOL WINAPI GetComputerNameA(char *buffer, DWORD *size);
IMPORT BOOL WINAPI GetComputerNameW(WCHAR *buffer, DWORD *size);

#define MARK 1234u
#define BIG 600u

static WCHAR wide[BIG];
static char narrow[BIG];

static void fill(void) {
    DWORD i;
    for (i = 0; i < BIG; i++) {
        wide[i] = 0x23;
        narrow[i] = '#';
    }
}

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

/* 入れ物の、触っていない `#` の前までの文字 (0 は `$` と書く)。 */
static void show(const char *name) {
    char text[80];
    DWORD i = 0;
    while (i < 79 && wide[i] != 0x23) {
        text[i] = wide[i] == 0 ? '$' : wide[i] < 0x7F ? (char)wide[i] : '?';
        i++;
    }
    text[i] = 0;
    put(name);
    put(" text=");
    put(text);
    put("\r\n");
}

static void variable(const char *label, const WCHAR *name, DWORD size) {
    DWORD got;
    fill();
    SetLastError(MARK);
    got = GetEnvironmentVariableW(name, size == 0 ? NULL : wide, size);
    result(label, got);
    show(label);
}

static void variables(void) {
    line("env.set", (DWORD)SetEnvironmentVariableA("SAKEWIDE_Mixed", "Value"));
    line("env.set_empty", (DWORD)SetEnvironmentVariableA("SAKEWIDE_EMPTY", ""));
    variable("env.same", L"SAKEWIDE_Mixed", BIG);
    variable("env.lower", L"sakewide_mixed", BIG);
    variable("env.exact", L"SAKEWIDE_MIXED", 6);
    variable("env.short", L"SAKEWIDE_MIXED", 5);
    variable("env.one", L"SAKEWIDE_MIXED", 1);
    variable("env.query", L"SAKEWIDE_MIXED", 0);
    variable("env.missing", L"SAKEWIDE_NONE", BIG);
    variable("env.missing_query", L"SAKEWIDE_NONE", 0);
    variable("env.empty", L"SAKEWIDE_EMPTY", BIG);
    variable("env.empty_one", L"SAKEWIDE_EMPTY", 1);
    variable("env.empty_query", L"SAKEWIDE_EMPTY", 0);
    variable("env.equals", L"SAKEWIDE_MIXED=", BIG);
    variable("env.no_name", L"", BIG);
    variable("env.foreign", L"SAKEWIDE_\x0E01", BIG);
}

static void version(const char *label, DWORD size) {
    static unsigned char info[300];
    DWORD *words = (DWORD *)info;
    DWORD i, last = 0, first_csd = 0;
    for (i = 0; i < 300; i++) {
        info[i] = 0xCC;
    }
    words[0] = size;
    SetLastError(MARK);
    result(label, (DWORD)GetVersionExW(info));
    line("  size", words[0]);
    line("  major", words[1]);
    line("  minor", words[2]);
    line("  build", words[3]);
    line("  platform", words[4]);
    line("  csd", words[5]);
    for (i = 20; i < 300; i++) {
        if (info[i] != 0xCC) {
            last = i;
            if (i < 276) {
                first_csd++;
            }
        }
    }
    line("  csd_bytes", first_csd);
    line("  last_written", last);
    line("  tail", words[69]);
    line("  tail2", words[70]);
}

static DWORD same_text(void) {
    DWORD i = 0;
    while (narrow[i] != 0 && (WCHAR)(unsigned char)narrow[i] == wide[i]) {
        i++;
    }
    return narrow[i] == 0 && wide[i] == 0;
}

static void directory(void) {
    DWORD ansi, size;
    fill();
    ansi = GetCurrentDirectoryA(BIG, narrow);
    SetLastError(MARK);
    size = GetCurrentDirectoryW(BIG, wide);
    result("dir.full", size == ansi);
    line("dir.same", same_text());
    SetLastError(MARK);
    result("dir.query", GetCurrentDirectoryW(0, NULL) == ansi + 1);
    fill();
    SetLastError(MARK);
    result("dir.short", GetCurrentDirectoryW(ansi, wide) == ansi + 1);
    line("dir.short.first", wide[0]);
    fill();
    SetLastError(MARK);
    result("dir.exact", GetCurrentDirectoryW(ansi + 1, wide) == ansi);
    line("dir.exact.end", wide[ansi]);
}

static void temp(const char *label, DWORD size) {
    fill();
    SetLastError(MARK);
    result(label, GetTempPathW(size, size == 0 ? NULL : wide));
    show(label);
}

static void computer(void) {
    DWORD ansi = BIG, size = BIG;
    fill();
    line("computer.ansi", (DWORD)GetComputerNameA(narrow, &ansi));
    SetLastError(MARK);
    result("computer.full", (DWORD)GetComputerNameW(wide, &size));
    line("computer.length", size == ansi);
    line("computer.counts", wide[size] == 0);
    line("computer.same", same_text());
    fill();
    size = ansi;
    SetLastError(MARK);
    result("computer.short", (DWORD)GetComputerNameW(wide, &size));
    line("computer.short.size", size == ansi + 1);
    line("computer.short.first", wide[0]);
    size = 0;
    SetLastError(MARK);
    result("computer.query", (DWORD)GetComputerNameW(NULL, &size));
    line("computer.query.size", size == ansi + 1);
    fill();
    size = ansi + 1;
    SetLastError(MARK);
    result("computer.exact", (DWORD)GetComputerNameW(wide, &size));
    line("computer.exact.size", size == ansi);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wideenv: start\r\n");
    variables();
    version("version.plain", 276);
    version("version.ex", 284);
    version("version.odd", 275);
    version("version.zero", 0);
    directory();
    SetEnvironmentVariableA("TMP", "C:\\Sake");
    temp("temp.full", BIG);
    temp("temp.exact", 9);
    temp("temp.short", 8);
    temp("temp.query", 0);
    computer();
    put("wideenv: end\r\n");
    ExitProcess(42);
}
