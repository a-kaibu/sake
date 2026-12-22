/*
 * SetFileApisToOEM の後の、ファイルの名前を受け取る残りの関数の縦断シナリオ: CreateProcessA・GetPrivateProfileStringA・
 * GetPrivateProfileIntA・GetTempFileNameA・GetTempPathA・FindFirstFileExA・SetEnvironmentVariableA・GetModuleFileNameA。英語の Windows の OEM のコードページは 437 で、0x81 は ü (1252 では 0xFC)。
 *
 * どの名前も、W の関数で作った `oü` で始まる項目を指す。見つかれば OEM、見つからなければ ANSI で読んでいる。
 * 同じ実行ファイルを引数 "child" で子として起こす。子は終了コード 7 で終わる。写したばかりの実行ファイルの初めての起動が残す最後の
 * エラー (0x714) は、二度目からは 0 になる Windows の覚えなので書かない。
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
IMPORT BOOL WINAPI CreateDirectoryW(const WCHAR *name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryW(const WCHAR *name);
IMPORT BOOL WINAPI CopyFileA(LPCSTR from, LPCSTR to, BOOL fail);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *into, DWORD size);
IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, LPCSTR directory, STARTUPINFOA *startup,
                                  PROCESS_INFORMATION *information);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT DWORD WINAPI GetPrivateProfileStringA(LPCSTR section, LPCSTR key, LPCSTR fallback, char *into, DWORD size, LPCSTR file);
IMPORT DWORD WINAPI GetPrivateProfileIntA(LPCSTR section, LPCSTR key, DWORD fallback, LPCSTR file);
IMPORT DWORD WINAPI GetTempFileNameA(LPCSTR directory, LPCSTR prefix, DWORD unique, char *into);
IMPORT DWORD WINAPI GetTempPathA(DWORD size, char *into);
IMPORT BOOL WINAPI SetEnvironmentVariableA(LPCSTR name, LPCSTR value);
IMPORT HANDLE WINAPI FindFirstFileExA(LPCSTR pattern, DWORD level, void *data, DWORD search, void *filter, DWORD flags);
IMPORT BOOL WINAPI FindClose(HANDLE find);

#define SENTINEL 0x1234u
#define BAD ((HANDLE)-1)

static char self[300];
static char made[300];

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

static void child(void) {
    static char command[] = "o\x81.exe child";
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION info = {0};
    DWORD code = 0;
    startup.cb = sizeof startup;
    line("process", (DWORD)CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &info));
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
    HANDLE find;
    put(mode);
    put("\r\n");
    child();
    SetLastError(SENTINEL);
    result("profile.int", GetPrivateProfileIntA("s", "k", 9, ".\\o\x81.ini"));
    result("profile.string", GetPrivateProfileStringA("s", "k", "none", into, sizeof into, ".\\o\x81.ini"));
    tail(" text", into);
    result("temp.directory", GetTempFileNameA("o\x81" "d", "pre", 0x12, into));
    tail(" name", into);
    result("temp.made", GetTempFileNameA("o\x81" "d", "pq", 0, made) != 0);
    result("temp.erase", (DWORD)DeleteFileA(made));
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
    fill(L"o\u00fc.ini", "[s]\r\nk=5\r\n");
    CreateDirectoryW(L"o\u00fc" L"d", NULL);
    every("ansi");
    SetFileApisToOEM();
    every("oem");
    SetFileApisToANSI();
    result("made.erase", (DWORD)DeleteFileA(made));
    DeleteFileW(L"o\u00fc.exe");
    DeleteFileW(L"o\u00fc.ini");
    result("rmdir", (DWORD)RemoveDirectoryW(L"o\u00fc" L"d"));
    ExitProcess(42);
}
