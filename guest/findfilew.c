/*
 * UTF-16 の名前のファイルの検索の縦断シナリオ (kernel32 の FindFirstFileW・FindNextFileW・FindClose)。吉里吉里は
 * ディレクトリを付けた UTF-16 の名前の FindFirstFileW でファイルの有無を確かめる。
 *
 * 現在のディレクトリに ffwdir を作り、大きさの違うファイル・日本語の名前のファイル・サブディレクトリを置いて、
 * guest/findfile.c と同じ問いを UTF-16 の名前でする。日本語の名前は Windows の ANSI のコードページに無くても一覧に
 * そのまま現れる。名前は ASCII でない単位を \uXXXX で書く。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

typedef struct {
    DWORD attributes;
    DWORD created[2];
    DWORD accessed[2];
    DWORD written[2];
    DWORD size_high;
    DWORD size_low;
    DWORD reserved0;
    DWORD reserved1;
    WCHAR name[260];
    WCHAR alternate[14];
} FIND_DATA;

IMPORT HANDLE WINAPI FindFirstFileW(const WCHAR *pattern, FIND_DATA *data);
IMPORT BOOL WINAPI FindNextFileW(HANDLE find, FIND_DATA *data);
IMPORT BOOL WINAPI FindClose(HANDLE find);
IMPORT HANDLE WINAPI CreateFileW(const WCHAR *name, DWORD access, DWORD share, LPVOID security, DWORD disposition, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI DeleteFileW(const WCHAR *name);

#define MARK 1234u
#define INVALID ((HANDLE)0xFFFFFFFFu)
#define FILLER 0xEEu
#define SECOND 10000000ull

static unsigned long long now;

/* 名前を書く。ASCII でない単位は \\uXXXX。 */
static void put_wide(const WCHAR *text) {
    char one[8];
    int i;
    for (; *text != 0; text++) {
        if (*text < 0x80u) {
            one[0] = (char)*text;
            one[1] = 0;
        } else {
            one[0] = '\\';
            one[1] = 'u';
            for (i = 0; i < 4; i++) {
                one[2 + i] = "0123456789abcdef"[(*text >> (12 - 4 * i)) & 0xFu];
            }
            one[6] = 0;
        }
        put(one);
    }
}

static void fill(FIND_DATA *data) {
    unsigned char *bytes = (unsigned char *)data;
    DWORD i;
    for (i = 0; i < sizeof *data; i++) {
        bytes[i] = FILLER;
    }
}

static unsigned long long joined(const DWORD *time) {
    return (unsigned long long)time[1] << 32 | time[0];
}

static int near(const DWORD *pair) {
    unsigned long long time = joined(pair);
    unsigned long long distance = time > now ? time - now : now - time;
    return distance < 60 * SECOND;
}

static void entry_line(const char *name, const FIND_DATA *data) {
    put(name);
    put(" name=");
    put_wide(data->name);
    put(" alternate=");
    if (data->alternate[0] == 0xEEEEu) {
        put("unwritten");
    } else {
        put_wide(data->alternate);
    }
    put(" attributes=");
    put_hex(data->attributes);
    put(" size=");
    put_hex(data->size_high);
    put(",");
    put_hex(data->size_low);
    /* dwReserved0 は再解析点でなければ決まった値を持たない (実機は実行ごとに違う値を書く) ので、書いたかだけを出す。 */
    put(" reserved0.written=");
    put_hex(data->reserved0 != 0xEEEEEEEEu);
    put(" times_near=");
    put_hex((DWORD)(near(data->created) | near(data->accessed) << 1 | near(data->written) << 2));
    put(" order=");
    put_hex((DWORD)(joined(data->created) <= joined(data->written)) | (DWORD)(joined(data->created) <= joined(data->accessed)) << 1);
    put("\r\n");
}

static void find_one(const char *name, const WCHAR *pattern) {
    FIND_DATA data;
    HANDLE found;
    fill(&data);
    SetLastError(MARK);
    found = FindFirstFileW(pattern, &data);
    if (found == INVALID) {
        put(name);
        put(" found=0 error=");
        put_hex(GetLastError());
        put(" written=");
        put_hex(data.attributes != 0xEEEEEEEEu);
        put("\r\n");
        return;
    }
    put(name);
    put(" found=1 error=");
    put_hex(GetLastError());
    put("\r\n");
    entry_line(name, &data);
    SetLastError(MARK);
    line("close", FindClose(found));
    line("close.error", GetLastError());
}

static void list(const char *name, const WCHAR *pattern) {
    FIND_DATA data;
    HANDLE found;
    DWORD count = 0;
    fill(&data);
    SetLastError(MARK);
    found = FindFirstFileW(pattern, &data);
    put(name);
    put(" first=");
    put_hex(found != INVALID);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    if (found == INVALID) {
        return;
    }
    for (;;) {
        BOOL more;
        put(name);
        put(".entry ");
        put_wide(data.name);
        put(" attributes=");
        put_hex(data.attributes);
        put(" size=");
        put_hex(data.size_low);
        put("\r\n");
        count++;
        fill(&data);
        SetLastError(MARK);
        more = FindNextFileW(found, &data);
        if (!more) {
            put(name);
            put(".end error=");
            put_hex(GetLastError());
            put(" written=");
            put_hex(data.attributes != 0xEEEEEEEEu);
            put("\r\n");
            break;
        }
        if (GetLastError() != MARK) {
            put(name);
            put(".next.error=");
            put_hex(GetLastError());
            put("\r\n");
        }
    }
    SetLastError(MARK);
    line("list.again", FindNextFileW(found, &data));
    line("list.again.error", GetLastError());
    SetLastError(MARK);
    line("list.close", FindClose(found));
    SetLastError(MARK);
    line("list.close.again", FindClose(found));
    line("list.close.again.error", GetLastError());
    line("list.count", count);
}

static void make(const char *name, const char *content, DWORD len) {
    DWORD written = 0;
    HANDLE file = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    if (len != 0) {
        WriteFile(file, content, len, &written, NULL);
    }
    CloseHandle(file);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("findfilew: start\r\n");
    GetSystemTimeAsFileTime(&now);
    CreateDirectoryA("ffwdir", NULL);
    CreateDirectoryA("ffwdir\\sub", NULL);
    make("ffwdir\\Alpha.txt", "abc", 3);
    make("ffwdir\\beta.TXT", "", 0);
    make("ffwdir\\gamma.dat", "12345", 5);
    make("ffwdir\\LongName.dat", "xy", 2);

    CloseHandle(CreateFileW(L"ffwdir\\\x65E5\x672C\x8A9E.txt", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL));

    find_one("exact", L"ffwdir\\Alpha.txt");
    find_one("case", L"ffwdir\\ALPHA.TXT");
    find_one("empty", L"ffwdir\\beta.TXT");
    find_one("long", L"ffwdir\\LongName.dat");
    find_one("japanese", L"ffwdir\\\x65E5\x672C\x8A9E.txt");
    find_one("dir", L"ffwdir\\sub");
    find_one("missing", L"ffwdir\\none.txt");
    find_one("missing_dir", L"nodir\\x.txt");
    find_one("trailing", L"ffwdir\\");
    find_one("empty_pattern", L"");
    find_one("dots.here", L"ffwdir\\sub\\.");
    find_one("dots.up", L"ffwdir\\sub\\..");
    find_one("dots.root", L"C:\\.");

    list("all", L"ffwdir\\*");
    list("txt", L"ffwdir\\*.txt");
    list("five", L"ffwdir\\?????.txt");
    list("dotted", L"ffwdir\\*.*");
    list("japanese", L"ffwdir\\\x65E5*");
    list("none", L"ffwdir\\*.zzz");

    DeleteFileW(L"ffwdir\\\x65E5\x672C\x8A9E.txt");
    DeleteFileA("ffwdir\\Alpha.txt");
    DeleteFileA("ffwdir\\beta.TXT");
    DeleteFileA("ffwdir\\gamma.dat");
    DeleteFileA("ffwdir\\LongName.dat");
    RemoveDirectoryA("ffwdir\\sub");
    RemoveDirectoryA("ffwdir");
    put("findfilew: exit\r\n");
    ExitProcess(42);
}
