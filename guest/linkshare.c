/*
 * 同じファイルの二つの名前 (ハードリンク) で共通になるものの縦断シナリオ。
 *
 * - same: ファイル番号・時刻・属性を、片方の名前で変えてもう片方で読む。
 * - share: 片方の名前で開いている間の、もう片方の名前の開く・消す・移すと、共有の指定。
 * - lock: 片方の名前のハンドルで掛けた範囲の錠が、もう片方の名前のハンドルに効くか。長さがすぐ見えるか。
 * - gone: 閉じると消えるハンドルと読むだけの属性の、もう片方の名前への効き方。
 * - list: ディレクトリの一覧に出る、もう片方の名前の大きさと属性。
 */
#include "out.h"

typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD volume;
    DWORD size_high;
    DWORD size_low;
    DWORD links;
    DWORD index_high;
    DWORD index_low;
} INFORMATION;

typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD size_high;
    DWORD size_low;
    DWORD reserved[2];
    char name[260];
    char alternate[14];
} FOUND;

IMPORT BOOL WINAPI CreateHardLinkA(LPCSTR name, LPCSTR existing, LPVOID security);
IMPORT BOOL WINAPI GetFileInformationByHandle(HANDLE file, INFORMATION *information);
IMPORT BOOL WINAPI SetFileTime(HANDLE file, const DWORD *created, const DWORD *accessed, const DWORD *written);
IMPORT BOOL WINAPI LockFile(HANDLE file, DWORD low, DWORD high, DWORD count_low, DWORD count_high);
IMPORT BOOL WINAPI MoveFileA(LPCSTR from, LPCSTR to);
IMPORT HANDLE WINAPI FindFirstFileA(LPCSTR pattern, FOUND *found);
IMPORT BOOL WINAPI FindClose(HANDLE find);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);

#define MARK 1234u
#define FILE_BEGIN 0
#define READ 0x80000000u
#define WRITE 0x40000000u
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

static HANDLE open_as(const char *name, DWORD access, DWORD share, DWORD flags) {
    SetLastError(MARK);
    return CreateFileA(name, access, share, NULL, OPEN_EXISTING, flags, NULL);
}

static void tried(const char *what, HANDLE file) {
    answer(what, file != INVALID_HANDLE_VALUE);
    if (file != INVALID_HANDLE_VALUE) {
        CloseHandle(file);
    }
}

static void make(const char *name, const char *text) {
    DWORD done;
    DWORD size = 0;
    HANDLE file = CreateFileA(name, WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    while (text[size] != 0) {
        size++;
    }
    WriteFile(file, text, size, &done, NULL);
    CloseHandle(file);
}

static void reset(void) {
    SetFileAttributesA("ls\\one", 0x80);
    SetFileAttributesA("ls\\two", 0x80);
    DeleteFileA("ls\\one");
    DeleteFileA("ls\\two");
    DeleteFileA("ls\\moved");
    make("ls\\one", "linked");
    CreateHardLinkA("ls\\two", "ls\\one", NULL);
}

static INFORMATION information(const char *name) {
    INFORMATION information = {0};
    HANDLE file = CreateFileA(name, 0, 7, NULL, OPEN_EXISTING, 0, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        GetFileInformationByHandle(file, &information);
        CloseHandle(file);
    }
    return information;
}

static void look(const char *name) {
    INFORMATION seen = information(name);
    put(" ");
    put(name);
    put_value(" attributes", seen.attributes);
    put_value(" size", seen.size_low);
    put_value(" links", seen.links);
}

static void same(void) {
    static const DWORD STAMP[2] = {0x11110000u, 0x01D00000u};
    INFORMATION one, two;
    HANDLE file;
    DWORD i, equal, done;
    reset();
    one = information("ls\\one");
    two = information("ls\\two");
    put_value("same index", one.index_low == two.index_low && one.index_high == two.index_high);
    for (equal = 1, i = 0; i < 6; i++) {
        equal &= one.times[i] == two.times[i];
    }
    put_value(" times", equal);
    put("\r\n");
    file = open_as("ls\\two", WRITE, 7, 0);
    SetFileTime(file, STAMP, NULL, STAMP);
    CloseHandle(file);
    one = information("ls\\one");
    put_value("same set created", one.times[0]);
    put_value(" written", one.times[4]);
    put("\r\n");
    file = open_as("ls\\two", WRITE, 7, 0);
    WriteFile(file, "x", 1, &done, NULL);
    CloseHandle(file);
    one = information("ls\\one");
    two = information("ls\\two");
    put_value("same wrote moved", one.times[4] != STAMP[0]);
    put_value(" equal", one.times[4] == two.times[4] && one.times[5] == two.times[5]);
    put("\r\n");
    SetFileAttributesA("ls\\two", 2);
    put_value("same hidden", GetFileAttributesA("ls\\one"));
    SetFileAttributesA("ls\\one", 0x80);
    put_value(" cleared", GetFileAttributesA("ls\\two"));
    put("\r\n");
}

static void share(void) {
    static const DWORD SHARES[] = {0, 1, 3};
    DWORD i;
    HANDLE first;
    for (i = 0; i < COUNT(SHARES); i++) {
        reset();
        first = open_as("ls\\one", READ, SHARES[i], 0);
        put_value("share", SHARES[i]);
        tried(" read", open_as("ls\\two", READ, 7, 0));
        tried(" write", open_as("ls\\two", WRITE, 7, 0));
        tried(" alone", open_as("ls\\two", READ, 0, 0));
        put("\r\n");
        SetLastError(MARK);
        answer(" delete", (DWORD)DeleteFileA("ls\\two"));
        look("ls\\one");
        put("\r\n");
        SetLastError(MARK);
        answer(" move", (DWORD)MoveFileA("ls\\one", "ls\\moved"));
        put("\r\n");
        CloseHandle(first);
    }
    reset();
    first = open_as("ls\\one", READ, 1, 0);
    SetLastError(MARK);
    answer("share move other", (DWORD)MoveFileA("ls\\two", "ls\\moved"));
    put("\r\n");
    CloseHandle(first);
}

static void lock(void) {
    char byte[8];
    DWORD done = 0;
    HANDLE first, second;
    reset();
    first = open_as("ls\\one", READ | WRITE, 7, 0);
    second = open_as("ls\\two", READ | WRITE, 7, 0);
    SetLastError(MARK);
    answer("lock first", (DWORD)LockFile(first, 0, 0, 4, 0));
    SetLastError(MARK);
    answer(" second", (DWORD)LockFile(second, 2, 0, 4, 0));
    SetLastError(MARK);
    answer(" read", (DWORD)ReadFile(second, byte, 4, &done, NULL));
    put("\r\n");
    SetFilePointer(second, 10, NULL, FILE_BEGIN);
    WriteFile(second, "0123", 4, &done, NULL);
    put_value("lock length", GetFileSize(first, NULL));
    SetFilePointer(second, 2, NULL, FILE_BEGIN);
    SetEndOfFile(second);
    put_value(" cut", GetFileSize(first, NULL));
    put("\r\n");
    CloseHandle(first);
    CloseHandle(second);
}

static void gone(void) {
    HANDLE first;
    reset();
    first = open_as("ls\\one", READ, 7, 0x04000000);
    tried("gone on close other", open_as("ls\\two", READ, 7, 0));
    CloseHandle(first);
    tried(" after one", open_as("ls\\one", READ, 7, 0));
    look("ls\\two");
    put("\r\n");
    reset();
    SetFileAttributesA("ls\\two", 1);
    SetLastError(MARK);
    answer("gone read only delete", (DWORD)DeleteFileA("ls\\one"));
    look("ls\\one");
    put("\r\n");
}

static void listed(const char *name) {
    FOUND found;
    HANDLE find = FindFirstFileA(name, &found);
    if (find != INVALID_HANDLE_VALUE) {
        put(" ");
        put(name);
        put_value(" attributes", found.attributes);
        put_value(" size", found.size_low);
        FindClose(find);
    }
}

static void list(void) {
    DWORD done;
    HANDLE file;
    reset();
    file = open_as("ls\\one", WRITE, 7, 0);
    WriteFile(file, "0123456789", 10, &done, NULL);
    CloseHandle(file);
    SetFileAttributesA("ls\\one", 2);
    put("list closed");
    listed("ls\\one");
    listed("ls\\two");
    put("\r\n");
    information("ls\\two");
    put("list opened");
    listed("ls\\two");
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("linkshare: start\r\n");
    CreateDirectoryA("ls", NULL);
    same();
    share();
    lock();
    gone();
    list();
    reset();
    DeleteFileA("ls\\one");
    DeleteFileA("ls\\two");
    SetLastError(MARK);
    answer("clean", (DWORD)RemoveDirectoryA("ls"));
    put("\r\nlinkshare: end\r\n");
    ExitProcess(42);
}
