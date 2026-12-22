/*
 * ファイルを探す・開く・時刻の残りの縦断シナリオ (kernel32 の FindFirstFileExA・FindFirstFileExW・GetFileAttributesExA・
 * SetFileTime・CreateFile2・OpenFile・SetFileApisToANSI・SetFileApisToOEM・AreFileApisANSI)。
 *
 * - find: 情報の深さ (0 から 3)・探し方 (0 から 3)・余分の引数・旗を変えて、見つけた名前の数と始めの名前と短い名前の有無。
 * - attributes: 情報の深さと、在るファイル・ディレクトリ・無い名前。
 * - time: 三つの時刻の指定の組ごとに、変わった時刻。書く権利の無いハンドル・0・0xFFFFFFFFFFFFFFFF。
 * - create2: 作り方ごとの答えと、余分の引数の大きさと旗。
 * - openfile: 旗ごとの答えと、返る構造体。
 *
 * 時刻は、入れた値との同じかどうかだけを書く。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned long long TIME;
typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD size_high;
    DWORD size_low;
    DWORD reserved[2];
    char name[260];
    char alternate[14];
    char padding[2];
} FOUND;
typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD size_high;
    DWORD size_low;
    DWORD reserved[2];
    WCHAR name[260];
    WCHAR alternate[14];
} FOUND_WIDE;
typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD size_high;
    DWORD size_low;
} ATTRIBUTES;
typedef struct {
    DWORD size;
    DWORD attributes;
    DWORD flags;
    DWORD quality;
    LPVOID security;
    HANDLE template_file;
} EXTENDED;
typedef struct {
    unsigned char size;
    unsigned char fixed;
    unsigned short error;
    unsigned short reserved[2];
    char path[128];
} OPENED;

IMPORT HANDLE WINAPI FindFirstFileExA(LPCSTR name, DWORD level, LPVOID found, DWORD search, LPVOID filter, DWORD flags);
IMPORT HANDLE WINAPI FindFirstFileExW(const WCHAR *name, DWORD level, LPVOID found, DWORD search, LPVOID filter, DWORD flags);
IMPORT BOOL WINAPI FindNextFileA(HANDLE find, FOUND *found);
IMPORT BOOL WINAPI FindClose(HANDLE find);
IMPORT BOOL WINAPI GetFileAttributesExA(LPCSTR name, DWORD level, ATTRIBUTES *attributes);
IMPORT BOOL WINAPI SetFileTime(HANDLE file, const TIME *created, const TIME *read, const TIME *written);
IMPORT BOOL WINAPI GetFileTime(HANDLE file, TIME *created, TIME *read, TIME *written);
IMPORT HANDLE WINAPI CreateFile2(const WCHAR *name, DWORD access, DWORD share, DWORD disposition, const EXTENDED *extended);
IMPORT int WINAPI OpenFile(LPCSTR name, OPENED *opened, DWORD style);
IMPORT void WINAPI SetFileApisToANSI(void);
IMPORT void WINAPI SetFileApisToOEM(void);
IMPORT BOOL WINAPI AreFileApisANSI(void);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *name);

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

static void find(const char *name, DWORD level, DWORD search, LPVOID filter, DWORD flags) {
    static FOUND found;
    static FOUND_WIDE wide;
    HANDLE handle;
    DWORD count = 0;
    DWORD i;
    for (i = 0; i < sizeof found; i++) {
        ((char *)&found)[i] = (char)0xCD;
    }
    put("find [");
    put(name);
    put("]");
    put_value(" level", level);
    put_value(" search", search);
    put_value(" filter", filter != NULL);
    put_value(" flags", flags);
    SetLastError(MARK);
    handle = FindFirstFileExA(name, level, &found, search, filter, flags);
    answer(" found", handle != INVALID_HANDLE_VALUE);
    if (handle != INVALID_HANDLE_VALUE) {
        put(" [");
        put(found.name);
        put("] [");
        put(found.alternate);
        put("]");
        do {
            count++;
        } while (FindNextFileA(handle, &found));
        put_value(" count", count);
        FindClose(handle);
    } else {
        put_value(" untouched", found.attributes == 0xCDCDCDCDu);
    }
    SetLastError(MARK);
    handle = FindFirstFileExW(widened(name), level, &wide, search, filter, flags);
    answer(" wide", handle != INVALID_HANDLE_VALUE);
    if (handle != INVALID_HANDLE_VALUE) {
        FindClose(handle);
    }
    put("\r\n");
}

static void finds(void) {
    static const char *const NAMES[] = {"more\\*", "more\\one.txt", "more\\*.txt", "more\\none*", "none\\*", "more", "more\\", "more\\sub\\*", ""};
    DWORD i;
    DWORD k;
    for (i = 0; i < COUNT(NAMES); i++) {
        for (k = 0; k < 5; k++) {
            find(NAMES[i], 0, k, NULL, 0);
        }
        find(NAMES[i], 1, 0, NULL, 0);
        find(NAMES[i], 1, 1, NULL, 2);
    }
    for (k = 2; k < 5; k++) {
        find("more\\*", k, 0, NULL, 0);
    }
    for (k = 1; k != 0x100; k *= 2) {
        find("more\\*", 0, 0, NULL, k);
    }
    find("more\\*", 0, 0, (LPVOID) "x", 0);
    find("none\\*", 7, 0, NULL, 0);
    find("none\\*", 0, 7, NULL, 0);
}

static void attributes(void) {
    static const char *const NAMES[] = {"more\\one.txt", "more", "more\\", "more\\none", "none\\none", "", "more\\*", "C:\\"};
    DWORD i;
    DWORD level;
    for (i = 0; i < COUNT(NAMES); i++) {
        for (level = 0; level < 3; level++) {
            ATTRIBUTES data;
            data.attributes = 0xCDCDCDCDu;
            data.size_high = data.size_low = 0xCDCDCDCDu;
            put("attributes [");
            put(NAMES[i]);
            put("]");
            put_value(" level", level);
            SetLastError(MARK);
            answer(" result", (DWORD)GetFileAttributesExA(NAMES[i], level, &data));
            put_value(" attributes", i == 7 ? data.attributes & 0x10 : data.attributes);
            put_value(" size", data.size_low);
            put_value(" high", data.size_high);
            put("\r\n");
        }
    }
    SetLastError(MARK);
    answer("attributes null", (DWORD)GetFileAttributesExA(NULL, 0, NULL));
    put("\r\n");
}

static void put_same(const char *name, TIME now, TIME before, TIME given) {
    put(name);
    put(now == given ? "=given" : now == before ? "=kept" : now == 0 ? "=zero" : "=other");
}

static void times(void) {
    static const TIME GIVEN[] = {125911584000000000ull, 125911584000000001ull, 0, 0xFFFFFFFFFFFFFFFFull, 0xFFFFFFFFFFFFFFFEull, 0x7FFFFFFFFFFFFFFFull, 0x8000000000000000ull, 1, 116444736000000000ull};
    static const DWORD ACCESS[] = {0x100, GENERIC_WRITE, GENERIC_READ, 0x80, 0x2, 0x4, 0};
    HANDLE file = CreateFileA("more\\one.txt", GENERIC_READ | GENERIC_WRITE, 3, NULL, OPEN_EXISTING, 0, NULL);
    HANDLE directory;
    TIME before[3];
    TIME now[3];
    DWORD i;
    DWORD k;
    for (i = 0; i < COUNT(GIVEN); i++) {
        for (k = 0; k < 8; k++) {
            GetFileTime(file, &before[0], &before[1], &before[2]);
            put_value("time given", i);
            put_value(" which", k);
            SetLastError(MARK);
            answer(" result", (DWORD)SetFileTime(file, k & 1 ? &GIVEN[i] : NULL, k & 2 ? &GIVEN[i] : NULL, k & 4 ? &GIVEN[i] : NULL));
            GetFileTime(file, &now[0], &now[1], &now[2]);
            put_same(" created", now[0], before[0], GIVEN[i]);
            put_same(" read", now[1], before[1], GIVEN[i]);
            put_same(" written", now[2], before[2], GIVEN[i]);
            put("\r\n");
        }
        /* 次の組のために、別の時刻に戻す。 */
        now[0] = 127000000000000000ull;
        now[1] = 127100000000000000ull;
        now[2] = 127200000000000000ull;
        SetFileTime(file, &now[0], &now[1], &now[2]);
    }
    /* 書いた後の時刻: 時刻を決めたハンドルで書いても残るか。 */
    {
        DWORD done;
        SetFileTime(file, NULL, NULL, &GIVEN[0]);
        WriteFile(file, "zz", 2, &done, NULL);
        GetFileTime(file, &now[0], &now[1], &now[2]);
        put_same("time after write", now[2], 0, GIVEN[0]);
        CloseHandle(file);
        file = CreateFileA("more\\one.txt", GENERIC_READ | GENERIC_WRITE, 3, NULL, OPEN_EXISTING, 0, NULL);
        GetFileTime(file, &now[0], &now[1], &now[2]);
        put_same(" reopened", now[2], 0, GIVEN[0]);
        WriteFile(file, "zz", 2, &done, NULL);
        SetFileTime(file, NULL, NULL, &GIVEN[3]);
        CloseHandle(file);
        file = CreateFileA("more\\one.txt", GENERIC_READ | GENERIC_WRITE, 3, NULL, OPEN_EXISTING, 0, NULL);
        GetFileTime(file, &now[0], &now[1], &now[2]);
        put_same(" written plainly", now[2], 0, GIVEN[0]);
        CloseHandle(file);
        file = CreateFileA("more\\one.txt", GENERIC_READ | GENERIC_WRITE, 3, NULL, OPEN_EXISTING, 0, NULL);
        SetFileTime(file, NULL, NULL, &GIVEN[0]);
        SetFileTime(file, NULL, NULL, &GIVEN[3]);
        WriteFile(file, "zz", 2, &done, NULL);
        CloseHandle(file);
        file = CreateFileA("more\\one.txt", GENERIC_READ | GENERIC_WRITE, 3, NULL, OPEN_EXISTING, 0, NULL);
        GetFileTime(file, &now[0], &now[1], &now[2]);
        put_same(" frozen", now[2], 0, GIVEN[0]);
        CloseHandle(file);
        put("\r\n");
    }
    for (i = 0; i < COUNT(ACCESS); i++) {
        file = CreateFileA("more\\one.txt", ACCESS[i], 3, NULL, OPEN_EXISTING, 0, NULL);
        put_value("time access", ACCESS[i]);
        SetLastError(MARK);
        answer(" result", (DWORD)SetFileTime(file, NULL, NULL, &GIVEN[0]));
        SetLastError(MARK);
        answer(" nothing", (DWORD)SetFileTime(file, NULL, NULL, NULL));
        CloseHandle(file);
        put("\r\n");
    }
    directory = CreateFileA("more\\sub", 0x100 | 0x80, 3, NULL, OPEN_EXISTING, 0x02000000, NULL);
    SetLastError(MARK);
    answer("time directory", (DWORD)SetFileTime(directory, &GIVEN[0], NULL, NULL));
    GetFileTime(directory, &now[0], &now[1], &now[2]);
    put_same(" created", now[0], 0, GIVEN[0]);
    CloseHandle(directory);
    SetLastError(MARK);
    answer(" null", (DWORD)SetFileTime(NULL, &GIVEN[0], NULL, NULL));
    SetLastError(MARK);
    answer(" closed", (DWORD)SetFileTime(directory, &GIVEN[0], NULL, NULL));
    SetLastError(MARK);
    answer(" output", (DWORD)SetFileTime(out, &GIVEN[0], NULL, NULL) == 7);
    put("\r\n");
}

static void create2(void) {
    static const char *const NAMES[] = {"more\\two.txt", "more\\new.txt", "none\\new.txt", "more\\sub", ""};
    static const DWORD SIZES[] = {0, 4, 23, 24, 25, 32};
    static const DWORD FLAGS[] = {0, 0x04000000, 0x02000000, 0x80000000u, 0x10000000, 0x08000000, 0x00100000, 0x1000, 0x20};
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

static void openfile(void) {
    static const DWORD STYLES[] = {0, 1, 2, 3, 0x10, 0x20, 0x30, 0x40, 0x70, 0x100, 0x200, 0x400, 0x800, 0x1000, 0x2000, 0x4000, 0x8000, 0x4001, 0x1001, 0x4400, 0x80000000u};
    static const char *const NAMES[] = {"more\\one.txt", "more\\gone.txt", "none\\gone.txt", "more\\sub", "", "one.txt"};
    static char here[260];
    DWORD prefix = GetCurrentDirectoryA(sizeof here, here);
    DWORD i;
    DWORD k;
    for (i = 0; i < COUNT(NAMES); i++) {
        for (k = 0; k < COUNT(STYLES); k++) {
            OPENED opened;
            int file;
            DWORD at;
            for (at = 0; at < sizeof opened; at++) {
                ((char *)&opened)[at] = (char)0xCD;
            }
            if (STYLES[k] == 0x8000) {
                /* 前に開いたファイルを、構造体の道筋で開き直す。 */
                SetLastError(MARK);
                file = OpenFile(NAMES[i], &opened, 0);
                if (file != -1 && file != 0) {
                    CloseHandle((HANDLE)file);
                }
            }
            put("openfile [");
            put(NAMES[i]);
            put("]");
            put_value(" style", STYLES[k]);
            SetLastError(MARK);
            file = OpenFile(NAMES[i], &opened, STYLES[k]);
            answer(" answer", file == -1 ? 0xFFFFFFFFu : file == 1 ? 1 : file == 0 ? 0 : 2);
            put_value(" size", opened.size);
            put_value(" fixed", opened.fixed);
            put_value(" code", opened.error);
            put_value(" reserved", opened.reserved[0] == 0xCDCD && opened.reserved[1] == 0xCDCD);
            put(" path=[");
            if ((unsigned char)opened.path[0] == 0xCD) {
                put("~");
            } else {
                opened.path[127] = 0;
                for (at = 0; at < prefix && at < 127 && opened.path[at] != 0 && (opened.path[at] | 0x20) == (here[at] | 0x20); at++) {
                }
                put(at == prefix ? "." : "");
                put(opened.path + (at == prefix ? prefix : 0));
            }
            put("]");
            if (file != -1 && file != 0 && file != 1) {
                CloseHandle((HANDLE)file);
            }
            put_value(" exists", GetFileAttributesA(NAMES[i]) != 0xFFFFFFFFu);
            put("\r\n");
            if (i == 0 && GetFileAttributesA(NAMES[0]) == 0xFFFFFFFFu) {
                make(NAMES[0], 5);
            }
            if (i == 1 || i == 5) {
                DeleteFileA(NAMES[i]);
            }
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("filemore: start\r\n");
    CreateDirectoryA("more", NULL);
    CreateDirectoryA("more\\sub", NULL);
    make("more\\one.txt", 5);
    make("more\\two.txt", 7);
    make("more\\three.dat", 0);
    finds();
    attributes();
    times();
    create2();
    openfile();
    SetLastError(MARK);
    answer("apis ansi", (DWORD)AreFileApisANSI());
    SetFileApisToOEM();
    answer(" oem", (DWORD)AreFileApisANSI());
    SetFileApisToANSI();
    answer(" back", (DWORD)AreFileApisANSI());
    put("\r\n");
    DeleteFileA("more\\one.txt");
    DeleteFileA("more\\two.txt");
    DeleteFileA("more\\three.dat");
    RemoveDirectoryA("more\\sub");
    answer("clean", (DWORD)RemoveDirectoryA("more"));
    put("\r\nfilemore: end\r\n");
    ExitProcess(42);
}
