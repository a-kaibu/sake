/*
 * ファイルの時刻を置く関数 (kernel32 の SetFileTime) の縦断シナリオ。欄ごとの NULL・0・-1・-2・負の値、向きの足りないハンドル、
 * 置いた後の読み書き、開き直した後を見る。時刻は置いた定数だけを書き、時計の値は前との比べだけを書く。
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
} FACTS;

IMPORT void WINAPI Sleep(DWORD time);
IMPORT BOOL WINAPI SetFileTime(HANDLE file, const TIME *creation, const TIME *access, const TIME *write);
IMPORT BOOL WINAPI GetFileTime(HANDLE file, TIME *creation, TIME *access, TIME *write);
IMPORT BOOL WINAPI GetFileAttributesExA(LPCSTR name, DWORD level, void *data);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);
IMPORT BOOL WINAPI CreatePipe(HANDLE *read, HANDLE *write, void *attributes, DWORD size);

#define SENTINEL 0x1234u
#define RW (GENERIC_READ | GENERIC_WRITE)

static const char *const NAME = "settime.tmp";
static const TIME ONE = {0x11112222u, 0x01A00000u};
static const TIME TWO = {0x33334444u, 0x01B00000u};
static const TIME THREE = {0x55556666u, 0x01C00000u};

static void one_time(const char *what, TIME time) {
    put(what);
    if (time.high >= 0x01D80000u && time.high < 0x10000000u) {
        put("=clock\r\n");
        return;
    }
    put("=");
    put_hex(time.high);
    put(" ");
    put_hex(time.low);
    put("\r\n");
}

static void times(HANDLE file) {
    TIME made = {7, 7};
    TIME seen = {7, 7};
    TIME wrote = {7, 7};
    line(" get", (DWORD)GetFileTime(file, &made, &seen, &wrote));
    one_time(" created", made);
    one_time(" accessed", seen);
    one_time(" written", wrote);
}

static void named(const char *what) {
    static FACTS facts;
    put(what);
    line("", (DWORD)GetFileAttributesExA(NAME, 0, &facts));
    one_time(" created", facts.creation);
    one_time(" accessed", facts.access);
    one_time(" written", facts.write);
}

static void set(const char *what, HANDLE file, const TIME *made, const TIME *seen, const TIME *wrote) {
    BOOL done;
    DWORD error;
    SetLastError(SENTINEL);
    done = SetFileTime(file, made, seen, wrote);
    error = GetLastError();
    put(what);
    line("", (DWORD)done);
    line(" error", error);
}

static HANDLE open(DWORD access, DWORD how) {
    return CreateFileA(NAME, access, 7, NULL, how, 0x80, NULL);
}

static void kept(const char *what, HANDLE file, const TIME *made, const TIME *seen, const TIME *wrote) {
    set(what, file, made, seen, wrote);
    times(file);
}

void entry(void) {
    static const TIME zero = {0, 0};
    static const TIME ones = {0xFFFFFFFFu, 0xFFFFFFFFu};
    static const TIME twos = {0xFFFFFFFEu, 0xFFFFFFFFu};
    static const TIME threes = {0xFFFFFFFDu, 0xFFFFFFFFu};
    static const TIME negative = {0, 0x80000000u};
    static const TIME highest = {0xFFFFFFFFu, 0x7FFFFFFFu};
    static const TIME low_only = {1, 0};
    HANDLE file;
    HANDLE other;
    HANDLE read = NULL;
    HANDLE write = NULL;
    DWORD count = 0;
    char text[8];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    DeleteFileA(NAME);
    file = open(RW, 2);
    WriteFile(file, "abcdefgh", 8, &count, NULL);
    kept("all", file, &ONE, &TWO, &THREE);
    named("all.named");
    kept("none", file, NULL, NULL, NULL);
    kept("created", file, &THREE, NULL, NULL);
    kept("accessed", file, NULL, &THREE, NULL);
    kept("written", file, NULL, NULL, &ONE);
    kept("zero", file, &zero, &zero, &zero);
    kept("one", file, &low_only, &low_only, &low_only);
    kept("reset", file, &ONE, &TWO, &THREE);
    kept("negative.created", file, &negative, NULL, NULL);
    kept("negative.accessed", file, NULL, &negative, NULL);
    kept("negative.written", file, NULL, NULL, &negative);
    kept("mixed", file, &TWO, &negative, &ONE);
    kept("threes", file, &threes, NULL, NULL);
    kept("highest", file, &highest, &highest, &highest);
    kept("reset", file, &ONE, &TWO, &THREE);
    /* 書くと書いた時刻が動き、置くと戻る。 */
    WriteFile(file, "12", 2, &count, NULL);
    CloseHandle(file);
    named("wrote.closed");
    file = open(RW, 3);
    kept("reset", file, &ONE, &TWO, &THREE);
    CloseHandle(file);
    named("reset.closed");
    file = open(RW, 3);
    WriteFile(file, "12", 2, &count, NULL);
    kept("wrote.then", file, &ONE, &TWO, &THREE);
    CloseHandle(file);
    named("wrote.then.closed");
    file = open(GENERIC_READ, 3);
    ReadFile(file, text, 4, &count, NULL);
    CloseHandle(file);
    named("read.closed");
    /* -1 は、そのハンドルの後の読み書きで時刻を動かさない。-2 は元に戻す。 */
    file = open(RW, 3);
    kept("ones", file, &ones, &ones, &ones);
    WriteFile(file, "34", 2, &count, NULL);
    CloseHandle(file);
    named("ones.wrote");
    file = open(RW, 3);
    kept("ones.written", file, NULL, NULL, &ones);
    kept("twos.written", file, NULL, NULL, &twos);
    WriteFile(file, "56", 2, &count, NULL);
    CloseHandle(file);
    named("twos.wrote");
    file = open(RW, 3);
    kept("reset", file, &ONE, &TWO, &THREE);
    kept("twos", file, &twos, &twos, &twos);
    CloseHandle(file);
    /* 他のハンドルにも見える。 */
    file = open(RW, 3);
    other = open(GENERIC_READ, 3);
    kept("seen.set", file, &TWO, &THREE, &ONE);
    put("seen.other\r\n");
    times(other);
    kept("reader", other, &ONE, NULL, NULL);
    CloseHandle(other);
    other = open(GENERIC_WRITE, 3);
    set("writer", other, &ONE, &TWO, &THREE);
    CloseHandle(other);
    other = open(0x100, 3);
    set("attributes", other, &THREE, NULL, NULL);
    CloseHandle(other);
    other = open(2, 3);
    set("data_only", other, &TWO, NULL, NULL);
    CloseHandle(other);
    other = open(0x80, 3);
    set("read_attributes", other, &TWO, NULL, NULL);
    set("read_attributes.none", other, NULL, NULL, NULL);
    CloseHandle(other);
    other = open(0, 3);
    set("no_access", other, &TWO, NULL, NULL);
    CloseHandle(other);
    named("after");
    CloseHandle(file);
    /* 読み取り専用のファイル。 */
    SetFileAttributesA(NAME, 1);
    other = open(0x100, 3);
    line("readonly.open", other != (HANDLE)-1);
    set("readonly", other, &TWO, NULL, NULL);
    CloseHandle(other);
    named("readonly.after");
    SetFileAttributesA(NAME, 0x80);
    DeleteFileA(NAME);
    /* ディレクトリ。 */
    other = CreateFileA(".", 0x100, 7, NULL, 3, 0x02000000u, NULL);
    line("directory.open", other != (HANDLE)-1);
    CloseHandle(other);
    /* ファイルでないもの。 */
    CreatePipe(&read, &write, NULL, 0);
    set("pipe.read", read, &ONE, &TWO, &THREE);
    set("pipe.read.none", read, NULL, NULL, NULL);
    set("pipe.write", write, &ONE, &TWO, &THREE);
    times(write);
    CloseHandle(read);
    CloseHandle(write);
    other = CreateFileA("NUL", RW, 7, NULL, 3, 0, NULL);
    set("nul", other, &ONE, &TWO, &THREE);
    set("nul.none", other, NULL, NULL, NULL);
    CloseHandle(other);
    other = CreateEventA(NULL, FALSE, FALSE, NULL);
    set("event", other, &ONE, &TWO, &THREE);
    CloseHandle(other);
    set("closed", other, &ONE, NULL, NULL);
    set("null", NULL, &ONE, NULL, NULL);
    set("invalid", (HANDLE)-1, &ONE, NULL, NULL);
    set("thread", (HANDLE)-2, &ONE, NULL, NULL);
    Sleep(0);
    ExitProcess(42);
}
