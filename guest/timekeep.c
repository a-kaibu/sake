/*
 * SetFileTime で決めた時刻が、同じハンドルか別のハンドルの後の書き込み・長さの変更・閉じること・移すこと・写すことで動くかのゲスト
 * (kernel32 の SetFileTime・GetFileTime)。
 *
 * 作った・触れた・書いた時刻のそれぞれを、決めた時刻のまま (set)、前に読んだ時刻のまま (kept)、前より遅い (later)、早い (earlier) で書く。
 * 触れた時刻は、Windows の設定によって動かないので、決めた後だけを書く。操作の間は時計の刻みより長く (60 ミリ秒) 眠る。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD low;
    DWORD high;
} STAMP;

IMPORT void WINAPI Sleep(DWORD time);
IMPORT BOOL WINAPI SetFileTime(HANDLE file, const STAMP *created, const STAMP *accessed, const STAMP *written);
IMPORT BOOL WINAPI GetFileTime(HANDLE file, STAMP *created, STAMP *accessed, STAMP *written);
IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);
IMPORT BOOL WINAPI MoveFileA(LPCSTR from, LPCSTR to);
IMPORT BOOL WINAPI CopyFileA(LPCSTR from, LPCSTR to, BOOL fail);

#define NAME "timekeep.tmp"
#define OTHER "timekeep.oth"
#define PAUSE 60u

/* 1829 年: どの機械の時計よりも前。 */
static const STAMP WANTED = {0x12345680u, 0x01000000u};
static const STAMP KEEP = {0xFFFFFFFFu, 0xFFFFFFFFu};
static const STAMP ZERO = {0, 0};
static STAMP before[3];
static int decided;

static const char *order(STAMP from, STAMP to) {
    LONGLONG a = (LONGLONG)from.high << 32 | from.low, b = (LONGLONG)to.high << 32 | to.low;
    return a == b ? "kept" : b > a ? "later" : "earlier";
}

static void show(const char *what, HANDLE file) {
    STAMP now[3];
    int i;
    BOOL got = GetFileTime(file, &now[0], &now[1], &now[2]);
    put("  ");
    put(what);
    put(got ? "" : " failed");
    for (i = 0; i < 3; i++) {
        put(" ");
        if (i == 1 && !decided) {
            put("-");
        } else {
            put(now[i].low == WANTED.low && now[i].high == WANTED.high ? "set" : order(before[i], now[i]));
        }
        before[i] = now[i];
    }
    put("\r\n");
}

static HANDLE open(DWORD access, DWORD disposition) {
    return CreateFileA(NAME, access, 3, NULL, disposition, 0x80, NULL);
}

static void add(HANDLE file) {
    DWORD count;
    Sleep(PAUSE);
    WriteFile(file, "body", 4, &count, NULL);
}

static HANDLE begin(const char *name) {
    HANDLE file;
    put(name);
    put("\r\n");
    DeleteFileA(NAME);
    file = open(0xC0000000u, 2);
    add(file);
    decided = 0;
    GetFileTime(file, &before[0], &before[1], &before[2]);
    return file;
}

/* 決めたハンドルで書き、閉じ、開き直して書く。 */
static void through(const char *name, const STAMP *created, const STAMP *accessed, const STAMP *written) {
    HANDLE file = begin(name);
    decided = accessed != NULL && accessed->low != 0;
    SetFileTime(file, created, accessed, written);
    show("set", file);
    add(file);
    show("write", file);
    Sleep(PAUSE);
    SetEndOfFile(file);
    show("end", file);
    CloseHandle(file);
    Sleep(PAUSE);
    file = open(0xC0000000u, 3);
    show("reopen", file);
    add(file);
    show("write.again", file);
    CloseHandle(file);
}

void entry(void) {
    HANDLE file;
    HANDLE second;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("timekeep: start\r\n");
    through("written", NULL, NULL, &WANTED);
    through("accessed", NULL, &WANTED, NULL);
    through("created", &WANTED, NULL, NULL);
    through("all", &WANTED, &WANTED, &WANTED);
    through("keep.written", NULL, NULL, &KEEP);
    through("keep.accessed", NULL, &KEEP, NULL);
    through("keep.all", &KEEP, &KEEP, &KEEP);
    through("zero", &ZERO, &ZERO, &ZERO);
    through("none", NULL, NULL, NULL);

    file = begin("other handle");
    second = open(0xC0000000u, 3);
    decided = 1;
    SetFileTime(file, NULL, &WANTED, &WANTED);
    show("set", second);
    add(second);
    show("second.write", file);
    SetFileTime(file, NULL, &WANTED, &WANTED);
    add(file);
    show("write", second);
    CloseHandle(second);
    show("second.close", file);
    CloseHandle(file);

    file = begin("undone");
    SetFileTime(file, NULL, NULL, &KEEP);
    SetFileTime(file, NULL, NULL, &ZERO);
    add(file);
    show("write", file);
    SetFileTime(file, NULL, NULL, &WANTED);
    SetFileTime(file, NULL, NULL, NULL);
    add(file);
    show("write.again", file);
    CloseHandle(file);

    file = begin("move");
    SetFileTime(file, &WANTED, &WANTED, &WANTED);
    CloseHandle(file);
    DeleteFileA(OTHER);
    Sleep(PAUSE);
    MoveFileA(NAME, OTHER);
    decided = 1;
    file = CreateFileA(OTHER, 0x80000000u, 3, NULL, 3, 0x80, NULL);
    show("moved", file);
    CloseHandle(file);
    CopyFileA(OTHER, NAME, FALSE);
    file = open(0x80000000u, 3);
    decided = 0;
    show("copied", file);
    CloseHandle(file);
    DeleteFileA(OTHER);
    DeleteFileA(NAME);
    put("timekeep: end\r\n");
    ExitProcess(42);
}
