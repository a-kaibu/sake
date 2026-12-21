/*
 * 初期化ファイルを読む縦断シナリオ (kernel32 の GetPrivateProfileStringA・GetPrivateProfileIntA)。体験版 (ShiinaRio 2011)
 * は起動で実行ファイルの横の .ini を読む。
 *
 * 現在のディレクトリに prof.ini を書き (ASCII だけ、CR LF)、その完全な名前と ".\prof.ini" で読む。
 *
 * - s.<名前>: GetPrivateProfileStringA の答え・最後のエラー (前に 1234)・入れ物の中身 (16 進、答えの 2 バイト先まで。
 *   入れ物は前に 0xCC で埋める)。
 * - i.<名前>: GetPrivateProfileIntA の答えと最後のエラー。
 */
#include "out.h"

IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *buffer);
IMPORT DWORD WINAPI GetPrivateProfileStringA(LPCSTR section, LPCSTR key, LPCSTR fallback, char *out, DWORD size,
                                             LPCSTR file);
IMPORT unsigned WINAPI GetPrivateProfileIntA(LPCSTR section, LPCSTR key, int fallback, LPCSTR file);

#define MARK 1234u
#define BIG 600

static const char INI[] =
    "; comment line\r\n"
    "[Main]\r\n"
    "Width=800\r\n"
    "  Spaced  =  value with spaces  \r\n"
    "Tabbed\t=\tx\t\r\n"
    "Quoted=\"in quotes\"\r\n"
    "Half=\"open\r\n"
    "Single='single'\r\n"
    "Empty=\r\n"
    "NoEquals\r\n"
    ";Hidden=yes\r\n"
    "Dup=first\r\n"
    "Dup=second\r\n"
    "Number=  42abc\r\n"
    "Negative=-17\r\n"
    "Hex=0x10\r\n"
    "Big=4294967295\r\n"
    "Plus=+5\r\n"
    "Blank=   \r\n"
    "Eq=a=b\r\n"
    "\r\n"
    "[ Padded ]\r\n"
    "Key=padded\r\n"
    "[main]\r\n"
    "Width=1024\r\n"
    "Extra=second section\r\n"
    "[Last]\r\n"
    "End=no newline";

static char path[BIG];
static unsigned char buffer[64];

static void hex_bytes(DWORD n) {
    DWORD i;
    for (i = 0; i < n && i < sizeof buffer; i++) {
        put(" ");
        put_hex(buffer[i]);
    }
}

static void s(const char *name, LPCSTR section, LPCSTR key, LPCSTR fallback, DWORD size, LPCSTR file) {
    DWORD i, got;
    for (i = 0; i < sizeof buffer; i++) {
        buffer[i] = 0xCC;
    }
    SetLastError(MARK);
    got = GetPrivateProfileStringA(section, key, fallback, (char *)buffer, size, file);
    put("s.");
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(GetLastError());
    hex_bytes(got + 2);
    put("\r\n");
}

static void i(const char *name, LPCSTR key, int fallback) {
    unsigned got;
    SetLastError(MARK);
    got = GetPrivateProfileIntA("Main", key, fallback, path);
    put("i.");
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    HANDLE file;
    DWORD written, n;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("profile: start\r\n");
    file = CreateFileA("prof.ini", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    WriteFile(file, INI, sizeof INI - 1, &written, NULL);
    CloseHandle(file);
    n = GetCurrentDirectoryA(BIG, path);
    if (path[n - 1] != '\\') {
        path[n++] = '\\';
    }
    path[n] = 0;
    {
        const char *tail = "prof.ini";
        while (*tail != 0) {
            path[n++] = *tail++;
        }
        path[n] = 0;
    }

    s("width", "Main", "Width", "def", 64, path);
    s("width_case", "MAIN", "width", "def", 64, path);
    s("dotslash", "Main", "Width", "def", 64, ".\\prof.ini");
    s("bare_name", "Main", "Width", "def", 64, "sake_prof_none.ini");
    s("spaced", "Main", "Spaced", "def", 64, path);
    s("tabbed", "Main", "Tabbed", "def", 64, path);
    s("quoted", "Main", "Quoted", "def", 64, path);
    s("half", "Main", "Half", "def", 64, path);
    s("single", "Main", "Single", "def", 64, path);
    s("empty", "Main", "Empty", "def", 64, path);
    s("noequals", "Main", "NoEquals", "def", 64, path);
    s("hidden", "Main", ";Hidden", "def", 64, path);
    s("hidden_plain", "Main", "Hidden", "def", 64, path);
    s("dup", "Main", "Dup", "def", 64, path);
    s("blank", "Main", "Blank", "def", 64, path);
    s("eq", "Main", "Eq", "def", 64, path);
    s("second_section", "Main", "Extra", "def", 64, path);
    s("padded", "Padded", "Key", "def", 64, path);
    s("padded_raw", " Padded ", "Key", "def", 64, path);
    s("last", "Last", "End", "def", 64, path);
    s("key_spaces", "Main", " Width ", "def", 64, path);
    s("missing", "Main", "Nope", "fallback", 64, path);
    s("missing_trail", "Main", "Nope", "fall back  ", 64, path);
    s("missing_null", "Main", "Nope", NULL, 64, path);
    s("missing_section", "Nope", "Width", "def", 64, path);
    s("missing_file", "Main", "Width", "def", 64, ".\\none.ini");
    s("short", "Main", "Spaced", "def", 6, path);
    s("short1", "Main", "Width", "def", 1, path);
    s("short_default", "Main", "Nope", "fallback", 4, path);
    s("keys", "Main", NULL, "def", 64, path);
    s("keys_short", "Main", NULL, "def", 12, path);
    s("keys_last", "Last", NULL, "def", 64, path);
    s("keys_missing", "Nope", NULL, "def", 64, path);
    s("sections", NULL, NULL, "def", 64, path);
    s("sections_short", NULL, NULL, "def", 9, path);
    s("sections_key", NULL, "Width", "def", 64, path);

    i("width", "Width", 7);
    i("number", "Number", 7);
    i("negative", "Negative", 7);
    i("hex", "Hex", 7);
    i("big", "Big", 7);
    i("plus", "Plus", 7);
    i("empty", "Empty", 7);
    i("blank", "Blank", 7);
    i("text", "Spaced", 7);
    i("missing", "Nope", 7);
    i("missing_neg", "Nope", -3);

    DeleteFileA("prof.ini");
    put("profile: exit\r\n");
    ExitProcess(42);
}
