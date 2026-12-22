/*
 * SetFileApisToOEM の後の、ファイルの名前を受け取る残りの関数の縦断シナリオ: CreateProcessA・LoadLibraryA・GetModuleHandleA・
 * GetModuleFileNameA・GetPrivateProfileStringA・GetPrivateProfileIntA・GetTempFileNameA・GetDriveTypeA・GetTempPathA・FindFirstFileExA・
 * SetEnvironmentVariableA。英語の Windows の OEM のコードページは 437 で、0x81 は ü (1252 では 0xFC)。
 *
 * どの名前も、W の関数で作った `oü` で始まる項目を指す。見つかれば OEM、見つからなければ ANSI で読んでいる。
 * 同じ実行ファイルを引数 "child" で子として起こす。子は終了コード 7 で終わる。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

typedef struct {
    DWORD cb;
    LPCSTR reserved;
    LPCSTR desktop;
    LPCSTR title;
    DWORD x, y, x_size, y_size, x_chars, y_chars, fill, flags;
    unsigned short show, reserved2;
    unsigned char *reserved3;
    HANDLE input, output, error;
} STARTUPINFOA;

typedef struct {
    HANDLE process;
    HANDLE thread;
    DWORD process_id;
    DWORD thread_id;
} PROCESS_INFORMATION;

typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD size_high;
    DWORD size_low;
    DWORD reserved[2];
    char name[260];
    char short_name[14];
} FOUND;

IMPORT void WINAPI SetFileApisToOEM(void);
IMPORT void WINAPI SetFileApisToANSI(void);
IMPORT HANDLE WINAPI CreateFileW(const WCHAR *name, DWORD access, DWORD share, LPVOID security, DWORD disposition, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI DeleteFileW(const WCHAR *name);
IMPORT DWORD WINAPI GetFileAttributesW(const WCHAR *name);
IMPORT BOOL WINAPI CreateDirectoryW(const WCHAR *name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryW(const WCHAR *name);
IMPORT BOOL WINAPI CopyFileA(LPCSTR from, LPCSTR to, BOOL fail);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *into, DWORD size);
IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, LPCSTR directory, STARTUPINFOA *startup,
                                  PROCESS_INFORMATION *information);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT DWORD WINAPI GetPrivateProfileStringA(LPCSTR section, LPCSTR key, LPCSTR fallback, char *into, DWORD size, LPCSTR file);
IMPORT DWORD WINAPI GetPrivateProfileIntA(LPCSTR section, LPCSTR key, DWORD fallback, LPCSTR file);
IMPORT DWORD WINAPI GetTempFileNameA(LPCSTR directory, LPCSTR prefix, DWORD unique, char *into);
IMPORT DWORD WINAPI GetDriveTypeA(LPCSTR root);
IMPORT DWORD WINAPI GetTempPathA(DWORD size, char *into);
IMPORT BOOL WINAPI SetEnvironmentVariableA(LPCSTR name, LPCSTR value);
IMPORT HANDLE WINAPI FindFirstFileExA(LPCSTR pattern, DWORD level, void *data, DWORD search, void *filter, DWORD flags);
IMPORT BOOL WINAPI FindClose(HANDLE find);

#define SENTINEL 0x1234u
#define BAD ((HANDLE)-1)

static char self[300];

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

static void child(const char *what, LPCSTR application, const char *first, LPCSTR directory) {
    static char command[64];
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION info = {0};
    const char *rest = " child";
    DWORD code = 0;
    DWORD at = 0;
    DWORD i;
    for (i = 0; first[i] != 0; i++) {
        command[at++] = first[i];
    }
    for (i = 0; rest[i] != 0; i++) {
        command[at++] = rest[i];
    }
    command[at] = 0;
    startup.cb = sizeof startup;
    SetLastError(SENTINEL);
    result(what, (DWORD)CreateProcessA(application, command, NULL, NULL, FALSE, 0, NULL, directory, &startup, &info));
    if (info.process != NULL) {
        WaitForSingleObject(info.process, 10000);
        GetExitCodeProcess(info.process, &code);
        line(" code", code);
        CloseHandle(info.process);
        CloseHandle(info.thread);
    }
}

static void every(const char *mode) {
    static char into[300];
    static FOUND data;
    HANDLE module;
    HANDLE find;
    put(mode);
    put("\r\n");
    child("process.command", NULL, "o\x81.exe", NULL);
    child("process.application", "o\x81.exe", "x", NULL);
    child("process.directory", self, "x", "o\x81" "d");
    SetLastError(SENTINEL);
    module = LoadLibraryA("o\x81.dll");
    result("load", module != NULL);
    result("handle", GetModuleHandleA("o\x81.dll") != NULL);
    result("handle.ansi", GetModuleHandleA("o\xfc.dll") != NULL);
    if (module != NULL) {
        result("module.name", GetModuleFileNameA(module, into, sizeof into) != 0);
        tail(" name", into);
        FreeLibrary(module);
    }
    SetLastError(SENTINEL);
    result("profile.int", GetPrivateProfileIntA("s", "k", 9, ".\\o\x81.ini"));
    result("profile.string", GetPrivateProfileStringA("s", "k", "none", into, sizeof into, ".\\o\x81.ini"));
    tail(" text", into);
    result("temp.directory", GetTempFileNameA("o\x81" "d", "pre", 0x12, into));
    tail(" name", into);
    result("temp.prefix", GetTempFileNameA(".", "p\x81q", 0x12, into));
    tail(" name", into);
    result("temp.made", GetTempFileNameA("o\x81" "d", "p\x81q", 0, into) != 0);
    result("temp.erase", (DWORD)DeleteFileA(into));
    result("drive", GetDriveTypeA("o\x81" "d"));
    SetEnvironmentVariableA("TMP", "C:\\o\x81");
    SetLastError(SENTINEL);
    result("temp.path", GetTempPathA(sizeof into, into));
    into[length(into) - 1] = 0;
    tail(" path", into);
    find = FindFirstFileExA("o\x81.e*", 0, &data, 0, NULL, 0);
    result("find.ex", find != BAD);
    if (find != BAD) {
        tail(" name", data.name);
        FindClose(find);
    }
}

static void fill(const WCHAR *name, const char *text) {
    DWORD written;
    HANDLE file = CreateFileW(name, GENERIC_WRITE, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, text, length(text), &written, NULL);
    CloseHandle(file);
}

void entry(void) {
    const char *line_text = GetCommandLineA();
    DWORD end = length(line_text);
    if (end > 6 && line_text[end - 5] == 'c' && line_text[end - 4] == 'h' && line_text[end - 1] == 'd') {
        ExitProcess(7);
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GetModuleFileNameA(NULL, self, sizeof self);
    CopyFileA(self, "o\xfc.exe", FALSE);
    CopyFileA("dllbase.dll", "o\xfc.dll", FALSE);
    fill(L"o\u00fc.ini", "[s]\r\nk=5\r\n");
    CreateDirectoryW(L"o\u00fc" L"d", NULL);
    every("ansi");
    SetFileApisToOEM();
    every("oem");
    SetFileApisToANSI();
    DeleteFileW(L"o\u00fc.exe");
    DeleteFileW(L"o\u00fc.dll");
    DeleteFileW(L"o\u00fc.ini");
    result("rmdir", (DWORD)RemoveDirectoryW(L"o\u00fc" L"d"));
    ExitProcess(42);
}
