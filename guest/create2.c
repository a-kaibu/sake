/*
 * CreateFile2 の縦断シナリオ (kernel32)。
 *
 * - 名前と作り方の組ごとの答えと最後のエラー。
 * - 余分の引数 (CREATEFILE2_EXTENDED_PARAMETERS) の大きさ・属性・旗・品質ごとの答えと、作ったファイルの属性。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef struct {
    DWORD size;
    DWORD attributes;
    DWORD flags;
    DWORD quality;
    LPVOID security;
    HANDLE template_file;
} EXTENDED;

IMPORT HANDLE WINAPI CreateFile2(const WCHAR *name, DWORD access, DWORD share, DWORD disposition, const EXTENDED *extended);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);

#define MARK 1234u
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put_value(name, value);
    put_value(" error", error);
}

static const WCHAR *widened(const char *text) {
    static WCHAR wide[300];
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        wide[i] = (unsigned char)text[i];
    }
    wide[i] = 0;
    return wide;
}

static void make(const char *name, DWORD size) {
    DWORD done;
    HANDLE file = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    WriteFile(file, "0123456789abcdef", size, &done, NULL);
    CloseHandle(file);
}

static void create2(void) {
    static const char *const NAMES[] = {"more\\two.txt", "more\\new.txt", "none\\new.txt", "more\\sub", ""};
    static const DWORD SIZES[] = {0, 4, 23, 24, 25, 32};
    static const DWORD FLAGS[] = {0, 0x04000000, 0x80000000u, 0x10000000, 0x08000000};
    EXTENDED extended;
    DWORD i;
    DWORD k;
    for (i = 0; i < COUNT(NAMES); i++) {
        for (k = 0; k < 7; k++) {
            HANDLE file;
            put("create2 [");
            put(NAMES[i]);
            put("]");
            put_value(" disposition", k);
            SetLastError(MARK);
            file = CreateFile2(widened(NAMES[i]), GENERIC_READ | GENERIC_WRITE, 0, k, NULL);
            answer(" made", file != INVALID_HANDLE_VALUE);
            CloseHandle(file);
            put("\r\n");
        }
        DeleteFileA("more\\new.txt");
    }
    for (i = 0; i < COUNT(SIZES) + COUNT(FLAGS) + 2; i++) {
        HANDLE file;
        extended.size = i < COUNT(SIZES) ? SIZES[i] : sizeof extended;
        extended.attributes = i < COUNT(SIZES) ? 0x20 : i < COUNT(SIZES) + COUNT(FLAGS) ? 0x80 : 0x100;
        extended.flags = i < COUNT(SIZES) || i >= COUNT(SIZES) + COUNT(FLAGS) ? 0 : FLAGS[i - COUNT(SIZES)];
        extended.quality = i == COUNT(SIZES) + COUNT(FLAGS) + 1 ? 0x100000 : 0;
        extended.security = NULL;
        extended.template_file = NULL;
        put_value("create2 size", extended.size);
        put_value(" attributes", extended.attributes);
        put_value(" flags", extended.flags);
        put_value(" quality", extended.quality);
        SetLastError(MARK);
        file = CreateFile2(widened("more\\made.txt"), GENERIC_READ | GENERIC_WRITE, 0, 4, &extended);
        answer(" made", file != INVALID_HANDLE_VALUE);
        CloseHandle(file);
        SetLastError(MARK);
        answer(" attributes", GetFileAttributesA("more\\made.txt"));
        DeleteFileA("more\\made.txt");
        put("\r\n");
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("create2: start\r\n");
    CreateDirectoryA("more", NULL);
    CreateDirectoryA("more\\sub", NULL);
    make("more\\two.txt", 5);
    create2();
    DeleteFileA("more\\two.txt");
    DeleteFileA("more\\made.txt");
    RemoveDirectoryA("more\\sub");
    RemoveDirectoryA("more");
    put("create2: end\r\n");
    ExitProcess(42);
}
