/*
 * ファイルの検索の縦断シナリオ (kernel32 の FindFirstFileA・FindNextFileA・FindClose)。吉里吉里2 (Delphi の FileExists) は
 * FindFirstFileA で C:\data.xp3 などの有無を確かめる。
 *
 * 現在のディレクトリに ffdir を作り、大きさの違うファイルとサブディレクトリを置いて、
 * - 名前そのもの (大文字と小文字を変えても) の検索: 見つけた名前 (ディスクの綴り)・属性・大きさ・短い名前・予約の欄・
 *   時刻 (今から 60 秒の内か)。
 * - 無いファイル・無いディレクトリ・終わりの区切り・ディレクトリそのものの検索。
 * - *・*.txt・?????.txt・*.* の一覧の順と、終わりの後の FindNextFileA、FindClose を二度。
 * - 見つからないときに WIN32_FIND_DATAA を書くか。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD attributes;
    DWORD created[2];
    DWORD accessed[2];
    DWORD written[2];
    DWORD size_high;
    DWORD size_low;
    DWORD reserved0;
    DWORD reserved1;
    char name[260];
    char alternate[14];
} FIND_DATA;

IMPORT HANDLE WINAPI FindFirstFileA(LPCSTR pattern, FIND_DATA *data);
IMPORT BOOL WINAPI FindNextFileA(HANDLE find, FIND_DATA *data);
IMPORT BOOL WINAPI FindClose(HANDLE find);

#define MARK 1234u
#define INVALID ((HANDLE)0xFFFFFFFFu)
#define FILLER 0xEEu
#define SECOND 10000000ull

static unsigned long long now;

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
    put(data->name);
    put(" alternate=");
    put(data->alternate[0] == (char)FILLER ? "unwritten" : data->alternate);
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

static void find_one(const char *name, const char *pattern) {
    FIND_DATA data;
    HANDLE found;
    fill(&data);
    SetLastError(MARK);
    found = FindFirstFileA(pattern, &data);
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

static void list(const char *name, const char *pattern) {
    FIND_DATA data;
    HANDLE found;
    DWORD count = 0;
    fill(&data);
    SetLastError(MARK);
    found = FindFirstFileA(pattern, &data);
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
        put(data.name);
        put(" attributes=");
        put_hex(data.attributes);
        put(" size=");
        put_hex(data.size_low);
        put("\r\n");
        count++;
        fill(&data);
        SetLastError(MARK);
        more = FindNextFileA(found, &data);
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
    line("list.again", FindNextFileA(found, &data));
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
    put("findfile: start\r\n");
    GetSystemTimeAsFileTime(&now);
    CreateDirectoryA("ffdir", NULL);
    CreateDirectoryA("ffdir\\sub", NULL);
    make("ffdir\\Alpha.txt", "abc", 3);
    make("ffdir\\beta.TXT", "", 0);
    make("ffdir\\gamma.dat", "12345", 5);
    make("ffdir\\LongFileName.text", "xy", 2);

    find_one("exact", "ffdir\\Alpha.txt");
    find_one("case", "ffdir\\ALPHA.TXT");
    find_one("empty", "ffdir\\beta.TXT");
    find_one("long", "ffdir\\LongFileName.text");
    find_one("dir", "ffdir\\sub");
    find_one("missing", "ffdir\\none.txt");
    find_one("missing_dir", "nodir\\x.txt");
    find_one("trailing", "ffdir\\");
    find_one("empty_pattern", "");

    list("all", "ffdir\\*");
    list("txt", "ffdir\\*.txt");
    list("five", "ffdir\\?????.txt");
    list("dotted", "ffdir\\*.*");
    list("none", "ffdir\\*.zzz");

    DeleteFileA("ffdir\\Alpha.txt");
    DeleteFileA("ffdir\\beta.TXT");
    DeleteFileA("ffdir\\gamma.dat");
    DeleteFileA("ffdir\\LongFileName.text");
    RemoveDirectoryA("ffdir\\sub");
    RemoveDirectoryA("ffdir");
    put("findfile: exit\r\n");
    ExitProcess(42);
}
