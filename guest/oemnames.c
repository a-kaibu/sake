/*
 * ファイルの名前を OEM のコードページで読み書きする切り替え (kernel32 の SetFileApisToOEM・SetFileApisToANSI) の縦断シナリオ。英語の
 * Windows の OEM のコードページは 437 で、0x81 は ü (1252 では 0xFC)。名前を受け取る関数と返す関数の両方を見る。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD size_high;
    DWORD size_low;
    DWORD reserved[2];
    char name[260];
    char short_name[14];
} FOUND;

typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD size_high;
    DWORD size_low;
    DWORD reserved[2];
    WCHAR name[260];
    WCHAR short_name[14];
} FOUND_WIDE;

IMPORT BOOL WINAPI AreFileApisANSI(void);
IMPORT void WINAPI SetFileApisToOEM(void);
IMPORT void WINAPI SetFileApisToANSI(void);
IMPORT HANDLE WINAPI CreateFileW(const WCHAR *name, DWORD access, DWORD share, LPVOID security, DWORD disposition, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI DeleteFileW(const WCHAR *name);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT DWORD WINAPI GetFileAttributesW(const WCHAR *name);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT HANDLE WINAPI FindFirstFileA(LPCSTR pattern, FOUND *data);
IMPORT HANDLE WINAPI FindFirstFileW(const WCHAR *pattern, FOUND_WIDE *data);
IMPORT BOOL WINAPI FindClose(HANDLE find);
IMPORT DWORD WINAPI GetFullPathNameA(LPCSTR name, DWORD size, char *into, char **part);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *into);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);
IMPORT BOOL WINAPI CreateDirectoryA(LPCSTR name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryA(LPCSTR name);
IMPORT BOOL WINAPI MoveFileA(LPCSTR from, LPCSTR to);
IMPORT BOOL WINAPI CopyFileA(LPCSTR from, LPCSTR to, BOOL fail);

#define SENTINEL 0x1234u
#define BAD ((HANDLE)-1)

static const WCHAR AS_ANSI[] = {'o', 0x81, 0x201E, '.', 't', 'm', 'p', 0};

static void result(const char *what, DWORD value) {
    DWORD error = GetLastError();
    line(what, value);
    line(" error", error);
    SetLastError(SENTINEL);
}

/* 道筋の最後の区切りの後ろを 16 進で書く。 */
static void tail(const char *what, const char *text) {
    DWORD start = 0;
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        if (text[i] == '\\') {
            start = i + 1;
        }
    }
    put(what);
    put("=");
    for (i = start; text[i] != 0; i++) {
        static const char digits[] = "0123456789abcdef";
        char pair[3];
        pair[0] = digits[((unsigned char)text[i]) >> 4];
        pair[1] = digits[((unsigned char)text[i]) & 15];
        pair[2] = 0;
        put(pair);
    }
    put("\r\n");
}

static BOOL make(const char *name) {
    HANDLE file = CreateFileA(name, GENERIC_WRITE, 0, NULL, 2, 0x80, NULL);
    if (file == BAD) {
        return FALSE;
    }
    CloseHandle(file);
    return TRUE;
}

static void found(const char *what, const char *pattern) {
    static FOUND data;
    HANDLE find;
    SetLastError(SENTINEL);
    find = FindFirstFileA(pattern, &data);
    result(what, find != BAD);
    if (find != BAD) {
        tail(" name", data.name);
        FindClose(find);
    }
}

static void every(const char *mode) {
    static char into[300];
    char *part = NULL;
    put(mode);
    line(" ansi", (DWORD)AreFileApisANSI());
    SetLastError(SENTINEL);
    result("make", (DWORD)make("o\x81\x84.tmp"));
    result("wide.oem", GetFileAttributesW(L"o\u00fc\u00e4.tmp") != 0xFFFFFFFFu);
    result("wide.ansi", GetFileAttributesW(AS_ANSI) != 0xFFFFFFFFu);
    result("attributes", GetFileAttributesA("o\x81\x84.tmp") != 0xFFFFFFFFu);
    result("attributes.other", GetFileAttributesA("o\xfc\xe4.tmp") != 0xFFFFFFFFu);
    result("case", GetFileAttributesA("O\x9a\x8e.TMP") != 0xFFFFFFFFu);
    result("set", (DWORD)SetFileAttributesA("o\x81\x84.tmp", 0x80));
    found("find", "o*.tmp");
    result("copy", (DWORD)CopyFileA("o\x81\x84.tmp", "o\xa0.two", FALSE));
    found("find.copy", "o*.two");
    result("move", (DWORD)MoveFileA("o\xa0.two", "o\xa1.two"));
    found("find.moved", "o*.two");
    result("delete.moved", (DWORD)DeleteFileA("o\xa1.two"));
    SetLastError(SENTINEL);
    result("full", GetFullPathNameA("x\x81y\\o\x84.tmp", 300, into, &part) != 0);
    tail(" full", into);
    tail(" part", part != NULL ? part : "");
    result("mkdir", (DWORD)CreateDirectoryA("d\x81", NULL));
    result("chdir", (DWORD)SetCurrentDirectoryA("d\x81"));
    result("current", GetCurrentDirectoryA(300, into) != 0);
    tail(" current", into);
    result("chdir.back", (DWORD)SetCurrentDirectoryA(".."));
    result("rmdir", (DWORD)RemoveDirectoryA("d\x81"));
    result("delete", (DWORD)DeleteFileA("o\x81\x84.tmp"));
}

/* 437 の上の半分の文字を一つずつ名前にし、W 版の検索で見える文字を書く。 */
static void table(void) {
    static FOUND_WIDE data;
    DWORD byte;
    for (byte = 0x80; byte <= 0xFF; byte++) {
        char name[] = "t?.oem";
        HANDLE find;
        name[1] = (char)byte;
        if (!make(name)) {
            put_hex(byte);
            put(" refused\r\n");
            continue;
        }
        find = FindFirstFileW(L"t?.oem", &data);
        put_hex(byte);
        line(" wide", find != BAD ? data.name[1] : 0);
        if (find != BAD) {
            FindClose(find);
        }
        found(" back", "t?.oem");
        DeleteFileA(name);
    }
}

/* 437 に無い文字の名前を A 版で受け取る。 */
static void outside(void) {
    static const WCHAR letters[] = {0x3042, 0x00C3, 0x20AC, 0x0410, 0x2019, 0x00A9, 0x0100, 0xFF21};
    DWORD i;
    for (i = 0; i < sizeof letters / sizeof letters[0]; i++) {
        WCHAR name[] = L"u?.oem";
        HANDLE file;
        name[1] = letters[i];
        file = CreateFileW(name, GENERIC_WRITE, 0, NULL, 2, 0x80, NULL);
        line("outside", letters[i]);
        line(" made", file != BAD);
        CloseHandle(file);
        found(" find", "u*.oem");
        DeleteFileW(name);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    every("start");
    SetLastError(SENTINEL);
    SetFileApisToOEM();
    result("oem", 0);
    every("oem");
    table();
    outside();
    SetFileApisToOEM();
    line("twice", (DWORD)AreFileApisANSI());
    SetFileApisToANSI();
    result("ansi", 0);
    every("ansi");
    ExitProcess(42);
}
