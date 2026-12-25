/*
 * 初期化ファイルへ書く縦断シナリオ (kernel32 の WritePrivateProfileStringA)。SkiFree は成績を entpack.ini へ書く。
 *
 * 現在のディレクトリの w.ini を毎回 `start` の中身にしてから (NULL なら消してから) 書き、戻り値・最後のエラー (前に 1234)・
 * 書いた後のファイルのバイトを出す (印字できないバイトは \r \n \t \xx。ファイルが無ければ `-`)。
 */
#include "out.h"

IMPORT BOOL WINAPI WritePrivateProfileStringA(LPCSTR section, LPCSTR key, LPCSTR value, LPCSTR file);
IMPORT DWORD WINAPI GetPrivateProfileStringA(LPCSTR section, LPCSTR key, LPCSTR fallback, char *out, DWORD size,
                                             LPCSTR file);
IMPORT unsigned WINAPI GetWindowsDirectoryA(char *buffer, unsigned size);

#define MARK 1234u
#define BIG 1024

static char bytes[BIG];
static char shown[BIG * 4];

static void dump(const char *file) {
    DWORD got = 0, i, at = 0;
    HANDLE handle = CreateFileA(file, GENERIC_READ, 1u, NULL, OPEN_EXISTING, 0x80u, NULL);
    if (handle == INVALID_HANDLE_VALUE) {
        put(" file=-\r\n");
        return;
    }
    ReadFile(handle, bytes, BIG, &got, NULL);
    CloseHandle(handle);
    for (i = 0; i < got; i++) {
        unsigned char c = (unsigned char)bytes[i];
        if (c >= 0x20 && c < 0x7F && c != '\\') {
            shown[at++] = (char)c;
        } else {
            shown[at++] = '\\';
            if (c == '\r') {
                shown[at++] = 'r';
            } else if (c == '\n') {
                shown[at++] = 'n';
            } else if (c == '\t') {
                shown[at++] = 't';
            } else {
                shown[at++] = "0123456789abcdef"[c >> 4];
                shown[at++] = "0123456789abcdef"[c & 15];
            }
        }
    }
    shown[at] = 0;
    put(" file=[");
    put(shown);
    put("]\r\n");
}

static void fill(const char *file, const char *start) {
    DWORD written;
    HANDLE handle;
    if (start == NULL) {
        DeleteFileA(file);
        return;
    }
    handle = CreateFileA(file, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    WriteFile(handle, start, length(start), &written, NULL);
    CloseHandle(handle);
}

static void call(const char *name, LPCSTR section, LPCSTR key, LPCSTR value, const char *file) {
    BOOL got;
    DWORD error;
    SetLastError(MARK);
    got = WritePrivateProfileStringA(section, key, value, file);
    error = GetLastError();
    put(name);
    put(" got=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
}

static void w(const char *name, const char *start, LPCSTR section, LPCSTR key, LPCSTR value) {
    fill(".\\w.ini", start);
    call(name, section, key, value, ".\\w.ini");
    dump(".\\w.ini");
}

#define TWO "[Main]\r\na=1\r\nb=2\r\n[Other]\r\nc=3\r\n"
#define LOOSE "; top\r\n\r\n[Main]\r\n  a  =  1  \r\n; note\r\nb=2\r\n\r\n\r\n[Other]\r\nc=3\r\n\r\n"
#define OPEN "[Main]\r\na=1"
#define NOTED "[Main]\r\na=1\r\n\r\n; about other\r\n\r\n[Other]\r\nc=3\r\n"
#define GAPS "[Main]\r\n\r\na=1\r\n\r\nb=2\r\n\r\n[Other]\r\n\r\nc=3\r\n\r\n\r\n"
#define SPACED "[Main]\r\n\ta\t=\t1\t\r\nq = \"old\"  \r\nbare\r\ne=   \r\n"
#define HEAD "[Main]\r\n[Other]\r\n"
#define DUP "[Main]\r\na=1\r\na=2\r\n[main]\r\na=3\r\nz=4\r\n"

void entry(void) {
    char windows[300];
    unsigned n;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("profwrite: start\r\n");

    w("new", NULL, "Main", "a", "1");
    w("empty", "", "Main", "a", "1");
    w("newline_only", "\r\n", "Main", "a", "1");
    w("add_key", TWO, "Main", "d", "4");
    w("add_key_last", TWO, "Other", "d", "4");
    w("add_section", TWO, "Third", "d", "4");
    w("replace", TWO, "Main", "a", "10");
    w("replace_case", TWO, "MAIN", "A", "10");
    w("same", TWO, "Main", "a", "1");
    w("value_spaces", TWO, "Main", "a", "  x y  ");
    w("value_quoted", TWO, "Main", "a", "\"q\"");
    w("value_empty", TWO, "Main", "a", "");
    w("value_equals", TWO, "Main", "a", "k=v");
    w("name_spaces", TWO, " Main ", " a ", "5");
    w("new_name_spaces", TWO, " New ", " k ", "5");
    w("delete_key", TWO, "Main", "a", NULL);
    w("delete_missing", TWO, "Main", "zz", NULL);
    w("delete_missing_section", TWO, "Zz", "a", NULL);
    w("delete_section", TWO, "Main", NULL, NULL);
    w("delete_section_value", TWO, "Main", NULL, "v");
    w("delete_last_section", TWO, "Other", NULL, NULL);
    w("delete_in_missing_file", NULL, "Main", "a", NULL);
    w("loose_add", LOOSE, "Main", "d", "4");
    w("loose_replace", LOOSE, "Main", "a", "10");
    w("loose_add_last", LOOSE, "Other", "d", "4");
    w("loose_add_section", LOOSE, "Third", "d", "4");
    w("loose_delete_key", LOOSE, "Main", "b", NULL);
    w("loose_delete_section", LOOSE, "Main", NULL, NULL);
    w("open_add", OPEN, "Main", "b", "2");
    w("open_replace", OPEN, "Main", "a", "2");
    w("open_add_section", OPEN, "New", "b", "2");
    w("dup_replace", DUP, "Main", "a", "9");
    w("dup_add", DUP, "Main", "z", "9");
    w("dup_delete", DUP, "Main", "a", NULL);
    w("flush", TWO, NULL, NULL, NULL);
    w("flush_missing", NULL, NULL, NULL, NULL);
    w("flush_open", OPEN, NULL, NULL, NULL);
    w("noted_add", NOTED, "Main", "d", "4");
    w("noted_delete_section", NOTED, "Main", NULL, NULL);
    w("gaps_add", GAPS, "Main", "d", "4");
    w("gaps_add_last", GAPS, "Other", "d", "4");
    w("gaps_delete_key", GAPS, "Main", "a", NULL);
    w("gaps_delete_section", GAPS, "Main", NULL, NULL);
    w("gaps_delete_last", GAPS, "Other", NULL, NULL);
    w("spaced_tab", SPACED, "Main", "a", "22");
    w("spaced_quote", SPACED, "Main", "q", "new");
    w("spaced_bare", SPACED, "Main", "bare", "5");
    w("spaced_blank", SPACED, "Main", "e", "5");
    w("spaced_delete", SPACED, "Main", "bare", NULL);
    w("head_add", HEAD, "Main", "a", "1");
    w("head_add_last", HEAD, "Other", "a", "1");
    w("open_delete_missing", OPEN, "Main", "zz", NULL);
    w("open_delete_missing_section", OPEN, "Zz", NULL, NULL);
    w("open_same", OPEN, "Main", "a", "1");
    w("missing_delete_section", NULL, "Main", NULL, NULL);
    w("blank_end_add_section", "[Main]\r\na=1\r\n\r\n\r\n", "New", "b", "2");

    n = GetWindowsDirectoryA(windows, 200);
    {
        const char *tail = "\\sake_profwrite.ini";
        while (*tail != 0) {
            windows[n++] = *tail++;
        }
        windows[n] = 0;
    }
    DeleteFileA(windows);
    call("bare", "Ski", "sSL", "12 34", "sake_profwrite.ini");
    dump(windows);
    {
        char got[64];
        DWORD i, count = GetPrivateProfileStringA("Ski", "sSL", "none", got, sizeof got, "sake_profwrite.ini");
        put("read ");
        for (i = 0; i < count; i++) {
            char one[2];
            one[0] = got[i];
            one[1] = 0;
            put(one);
        }
        put("\r\n");
    }
    DeleteFileA(windows);
    DeleteFileA(".\\w.ini");
    put("profwrite: exit\r\n");
    ExitProcess(42);
}
