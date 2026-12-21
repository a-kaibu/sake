/*
 * ファイルの時刻と番号の縦断シナリオ (kernel32 の GetFileTime・GetFileAttributesExW・FindFirstFileA・GetFileInformationByHandle)。
 * 作る・書く・置き換える・切り詰める・写す・移す・消して作り直す、の前後で時刻が動くかを確かめる。
 *
 * 時刻は実行のたびに違うので、前の時刻との比べ (same・later・earlier) だけを書く。操作の間は時計の刻みより長く (60 ミリ秒) 眠る。
 * 最後に触れた時刻は、Windows の設定によって動かないので見ない。ディレクトリの時刻は、検索では親の一覧に遅れて写るので、
 * GetFileAttributesExW で見る。
 *
 * 消すか移して空いた名前に 15 秒までの間に作るか移したファイルは、前のファイルの作った時刻を継ぐ (NTFS のトンネリング)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD low;
    DWORD high;
} TIME;

typedef struct {
    DWORD attributes;
    TIME creation;
    TIME access;
    TIME write;
    DWORD size_high;
    DWORD size_low;
    DWORD reserved[2];
    char name[260];
    char short_name[14];
} FOUND;

typedef struct {
    DWORD attributes;
    TIME creation;
    TIME access;
    TIME write;
    DWORD volume;
    DWORD size_high;
    DWORD size_low;
    DWORD links;
    DWORD index_high;
    DWORD index_low;
} INFORMATION;

typedef struct {
    TIME creation;
    TIME write;
} STAMP;

IMPORT void WINAPI Sleep(DWORD time);
IMPORT HANDLE WINAPI FindFirstFileA(LPCSTR pattern, FOUND *data);
IMPORT BOOL WINAPI FindClose(HANDLE find);
IMPORT BOOL WINAPI GetFileTime(HANDLE file, TIME *creation, TIME *access, TIME *write);
IMPORT BOOL WINAPI GetFileInformationByHandle(HANDLE file, INFORMATION *info);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT BOOL WINAPI MoveFileA(LPCSTR from, LPCSTR to);
IMPORT BOOL WINAPI CopyFileA(LPCSTR from, LPCSTR to, BOOL fail);
IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);
IMPORT BOOL WINAPI MoveFileExA(LPCSTR from, LPCSTR to, DWORD flags);
IMPORT BOOL WINAPI GetFileAttributesExW(const unsigned short *name, DWORD level, void *data);

#define OPEN_ALWAYS 4u
#define TRUNCATE_EXISTING 5u
#define MARK 1234u
#define PAUSE 60u

static const char *order(TIME from, TIME to) {
    LONGLONG a = (LONGLONG)from.high << 32 | from.low, b = (LONGLONG)to.high << 32 | to.low;
    return a == b ? "same" : b > a ? "later" : "earlier";
}

static STAMP seen(const char *name) {
    FOUND found;
    STAMP stamp = {{0, 0}, {0, 0}};
    HANDLE find = FindFirstFileA(name, &found);
    if (find == INVALID_HANDLE_VALUE) {
        put("find failed\r\n");
        return stamp;
    }
    FindClose(find);
    stamp.creation = found.creation;
    stamp.write = found.write;
    return stamp;
}

static STAMP directory(void) {
    static const unsigned short NAME[] = {'f', 't', '-', 'd', 'i', 'r', 0};
    struct {
        DWORD attributes;
        TIME creation;
        TIME access;
        TIME write;
        DWORD size[2];
    } data;
    STAMP stamp = {{0, 0}, {0, 0}};
    if (!GetFileAttributesExW(NAME, 0, &data)) {
        put("attributes failed\r\n");
        return stamp;
    }
    stamp.creation = data.creation;
    stamp.write = data.write;
    return stamp;
}

static STAMP held(HANDLE file) {
    STAMP stamp = {{0, 0}, {0, 0}};
    TIME access;
    if (!GetFileTime(file, &stamp.creation, &access, &stamp.write)) {
        put("time failed\r\n");
    }
    return stamp;
}

static void compare(const char *name, STAMP before, STAMP after) {
    put(name);
    put(" created=");
    put(order(before.creation, after.creation));
    put(" written=");
    put(order(before.write, after.write));
    put("\r\n");
}

static HANDLE open(const char *name, DWORD disposition) {
    return CreateFileA(name, GENERIC_READ | GENERIC_WRITE, 7, NULL, disposition, 0x80, NULL);
}

static void fill(const char *name, DWORD disposition, const char *text, DWORD length) {
    DWORD written;
    HANDLE file = open(name, disposition);
    WriteFile(file, text, length, &written, NULL);
    CloseHandle(file);
}

static INFORMATION number(const char *name) {
    INFORMATION info = {0};
    HANDLE file = open(name, OPEN_EXISTING);
    GetFileInformationByHandle(file, &info);
    CloseHandle(file);
    return info;
}

static void same_number(const char *name, INFORMATION before, INFORMATION after) {
    line(name, before.index_high == after.index_high && before.index_low == after.index_low);
}

static void clear(void) {
    DeleteFileA("ft-a.tmp");
    DeleteFileA("ft-b.tmp");
    DeleteFileA("ft-c.tmp");
    DeleteFileA("ft-d.tmp");
    DeleteFileA("ft-dir\\x.tmp");
    DeleteFileA("ft-dir\\y.tmp");
    RemoveDirectoryA("ft-dir");
}

void entry(void) {
    HANDLE file, event;
    STAMP first, last, source, target, now;
    INFORMATION one, two;
    TIME creation, write;
    DWORD count, whole;
    char byte;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("filetimes: start\r\n");
    clear();

    /* 作ったばかりの時刻、持っているハンドルと名前の時刻、書いた後。 */
    file = open("ft-a.tmp", CREATE_NEW);
    first = held(file);
    compare("new.name", first, seen("ft-a.tmp"));
    Sleep(PAUSE);
    ReadFile(file, &byte, 1, &count, NULL);
    compare("read", first, held(file));
    WriteFile(file, "0123456789", 10, &count, NULL);
    CloseHandle(file);
    last = seen("ft-a.tmp");
    compare("write", first, last);
    Sleep(PAUSE);
    file = open("ft-a.tmp", OPEN_EXISTING);
    compare("reopen", last, held(file));
    WriteFile(file, "x", 0, &count, NULL);
    CloseHandle(file);
    compare("write.empty", last, seen("ft-a.tmp"));

    /* 開いただけ、切り詰め、置き換え。 */
    file = open("ft-a.tmp", OPEN_ALWAYS);
    CloseHandle(file);
    compare("open_always", last, seen("ft-a.tmp"));
    file = open("ft-a.tmp", OPEN_EXISTING);
    SetFilePointer(file, 4, NULL, 0);
    SetEndOfFile(file);
    CloseHandle(file);
    now = seen("ft-a.tmp");
    compare("truncate", last, now);
    last = now;
    Sleep(PAUSE);
    file = open("ft-a.tmp", OPEN_EXISTING);
    SetFilePointer(file, 4, NULL, 0);
    SetEndOfFile(file);
    CloseHandle(file);
    now = seen("ft-a.tmp");
    compare("truncate.same", last, now);
    last = now;
    one = number("ft-a.tmp");
    Sleep(PAUSE);
    file = open("ft-a.tmp", CREATE_ALWAYS);
    CloseHandle(file);
    now = seen("ft-a.tmp");
    compare("create_always", last, now);
    same_number("create_always.number", one, number("ft-a.tmp"));
    last = now;
    Sleep(PAUSE);
    file = open("ft-a.tmp", TRUNCATE_EXISTING);
    CloseHandle(file);
    now = seen("ft-a.tmp");
    compare("truncate_existing", last, now);
    last = now;
    Sleep(PAUSE);
    SetFileAttributesA("ft-a.tmp", 2);
    compare("attributes", last, seen("ft-a.tmp"));
    SetFileAttributesA("ft-a.tmp", 0x80);

    /* 写し: 無い先、在る先。 */
    source = seen("ft-a.tmp");
    Sleep(PAUSE);
    CopyFileA("ft-a.tmp", "ft-b.tmp", TRUE);
    target = seen("ft-b.tmp");
    compare("copy.new", source, target);
    compare("copy.source", source, seen("ft-a.tmp"));
    Sleep(PAUSE);
    fill("ft-c.tmp", CREATE_NEW, "cc", 2);
    target = seen("ft-c.tmp");
    one = number("ft-c.tmp");
    Sleep(PAUSE);
    CopyFileA("ft-a.tmp", "ft-c.tmp", FALSE);
    now = seen("ft-c.tmp");
    compare("copy.over", target, now);
    compare("copy.over.source", source, now);
    same_number("copy.over.number", one, number("ft-c.tmp"));

    /* 移す。 */
    one = number("ft-b.tmp");
    target = seen("ft-b.tmp");
    Sleep(PAUSE);
    MoveFileA("ft-b.tmp", "ft-d.tmp");
    compare("move", target, seen("ft-d.tmp"));
    two = number("ft-d.tmp");
    same_number("move.number", one, two);
    /* 移した後の空いた名前に作る、消した後の名前に作る。 */
    fill("ft-b.tmp", CREATE_NEW, "bb", 2);
    now = seen("ft-b.tmp");
    compare("remake.moved", target, now);
    same_number("remake.moved.number", one, number("ft-b.tmp"));
    target = seen("ft-c.tmp");
    one = number("ft-c.tmp");
    DeleteFileA("ft-c.tmp");
    Sleep(PAUSE);
    fill("ft-c.tmp", CREATE_NEW, "c", 1);
    compare("remake.deleted", target, seen("ft-c.tmp"));
    same_number("remake.deleted.number", one, number("ft-c.tmp"));
    target = seen("ft-c.tmp");
    DeleteFileA("ft-c.tmp");
    Sleep(PAUSE);
    fill("FT-C.TMP", CREATE_NEW, "c", 1);
    compare("remake.upper", target, seen("ft-c.tmp"));
    target = seen("ft-c.tmp");
    DeleteFileA("ft-c.tmp");
    Sleep(PAUSE);
    MoveFileA("ft-b.tmp", "ft-c.tmp");
    compare("move.over_deleted", target, seen("ft-c.tmp"));
    compare("move.over_deleted.source", now, seen("ft-c.tmp"));

    /* ディレクトリの時刻と、中の名前を作る・書く・移す・消す。 */
    CreateDirectoryA("ft-dir", NULL);
    first = directory();
    Sleep(PAUSE);
    fill("ft-dir\\x.tmp", CREATE_NEW, "", 0);
    last = directory();
    compare("directory.child", first, last);
    Sleep(PAUSE);
    fill("ft-dir\\x.tmp", OPEN_EXISTING, "xx", 2);
    now = directory();
    compare("directory.child_write", last, now);
    Sleep(PAUSE);
    MoveFileA("ft-dir\\x.tmp", "ft-dir\\y.tmp");
    last = directory();
    compare("directory.move", now, last);
    Sleep(PAUSE);
    DeleteFileA("ft-dir\\y.tmp");
    now = directory();
    compare("directory.delete", last, now);
    RemoveDirectoryA("ft-dir");
    Sleep(PAUSE);
    CreateDirectoryA("ft-dir", NULL);
    compare("remake.directory", now, directory());

    /* 空でないファイルを TRUNCATE_EXISTING で開く。 */
    fill("ft-a.tmp", CREATE_ALWAYS, "0123", 4);
    last = seen("ft-a.tmp");
    Sleep(PAUSE);
    file = open("ft-a.tmp", TRUNCATE_EXISTING);
    CloseHandle(file);
    compare("truncate_existing.some", last, seen("ft-a.tmp"));

    /* 在る名前の上に移す、消した名前に写す、15 秒を過ぎてから作る。 */
    source = seen("ft-a.tmp");
    target = seen("ft-c.tmp");
    one = number("ft-a.tmp");
    Sleep(PAUSE);
    MoveFileExA("ft-a.tmp", "ft-c.tmp", 1);
    now = seen("ft-c.tmp");
    compare("move.replace", target, now);
    compare("move.replace.source", source, now);
    same_number("move.replace.number", one, number("ft-c.tmp"));
    DeleteFileA("ft-c.tmp");
    CopyFileA("ft-d.tmp", "ft-c.tmp", TRUE);
    compare("copy.over_deleted", now, seen("ft-c.tmp"));
    target = seen("ft-c.tmp");
    DeleteFileA("ft-c.tmp");
    Sleep(17000);
    fill("ft-c.tmp", CREATE_NEW, "c", 1);
    compare("remake.late", target, seen("ft-c.tmp"));

    /* NULL の受け取り先と、ファイルでないハンドル。 */
    file = open("ft-c.tmp", OPEN_EXISTING);
    SetLastError(MARK);
    line("null.all", (DWORD)GetFileTime(file, NULL, NULL, NULL));
    line("null.all.error", GetLastError());
    line("null.access", (DWORD)GetFileTime(file, &creation, NULL, &write));
    last = seen("ft-c.tmp");
    now.creation = creation;
    now.write = write;
    compare("null.access", last, now);
    CloseHandle(file);
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    creation.low = creation.high = 0x5A5A5A5Au;
    SetLastError(MARK);
    line("event", (DWORD)GetFileTime(event, &creation, NULL, NULL));
    line("event.error", GetLastError());
    line("event.kept", creation.low == 0x5A5A5A5Au && creation.high == 0x5A5A5A5Au);
    SetLastError(MARK);
    whole = (DWORD)GetFileTime(INVALID_HANDLE_VALUE, &creation, NULL, NULL);
    line("invalid", whole);
    line("invalid.error", GetLastError());
    clear();
    put("filetimes: exit\r\n");
    ExitProcess(42);
}
