/*
 * GetFinalPathNameByHandle。作った場所は実行のたびに違うので、現在のディレクトリのハンドルの答えより後ろの部分を出力し、
 * 大文字と小文字は、書いた名前でなく置かれた名前になることを見る。入れ物の大きさと旗の扱い、ファイルでないハンドルの答えも出す。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT DWORD WINAPI GetFinalPathNameByHandleW(HANDLE file, unsigned short *path, DWORD size, DWORD flags);
IMPORT DWORD WINAPI GetFinalPathNameByHandleA(HANDLE file, char *path, DWORD size, DWORD flags);
IMPORT BOOL WINAPI CreateDirectoryA(const char *name, void *security);
IMPORT BOOL WINAPI CreatePipe(HANDLE *reader, HANDLE *writer, void *security, DWORD size);

#define MARK 1234u
#define BACKUP 0x02000000u
#define ROOM 1024u

static unsigned short wide[ROOM];
static char narrow[ROOM];
static DWORD base_length;
static unsigned short base[ROOM];

static HANDLE open_at(const char *name, DWORD flags) {
    return CreateFileA(name, GENERIC_READ, 7, NULL, OPEN_EXISTING, flags, NULL);
}

static void report(const char *name, DWORD answer) {
    DWORD error = GetLastError();
    put(name);
    put(" length=");
    put_hex(answer);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static void put_wide(const unsigned short *text, DWORD from, DWORD to) {
    char piece[2];
    DWORD i;
    piece[1] = 0;
    for (i = from; i < to; i++) {
        piece[0] = text[i] < 0x80 ? (char)text[i] : '?';
        put(piece);
    }
}

static int begins(const unsigned short *text, DWORD length) {
    DWORD i;
    if (length < base_length) return 0;
    for (i = 0; i < base_length; i++)
        if (text[i] != base[i]) return 0;
    return 1;
}

/* 現在のディレクトリの下の名前は、ディレクトリより後ろを出力する。 */
static void shown(const char *name, HANDLE file, DWORD flags) {
    DWORD answer;
    SetLastError(MARK);
    answer = GetFinalPathNameByHandleW(file, wide, ROOM, flags);
    put(name);
    put(" tail=");
    if (answer < ROOM && begins(wide, answer))
        put_wide(wide, base_length < answer && wide[base_length] == '\\' ? base_length + 1 : base_length, answer);
    else
        put("(outside)");
    put("\r\n");
}

/* 長さは、要る長さ (終わりの 0 を含まない) との差で出す。 */
static void sizes(HANDLE file) {
    DWORD full, i;
    SetLastError(MARK);
    full = GetFinalPathNameByHandleW(file, wide, ROOM, 0);
    report("full", full != 0);
    report("null", GetFinalPathNameByHandleW(file, NULL, 0, 0) - full);
    wide[0] = 0x55;
    report("zero", GetFinalPathNameByHandleW(file, wide, 0, 0) - full);
    line("zero.untouched", wide[0] == 0x55);
    for (i = 0; i < ROOM; i++) wide[i] = 0x55;
    report("short", GetFinalPathNameByHandleW(file, wide, full, 0) - full);
    line("short.untouched", wide[0] == 0x55);
    report("exact", GetFinalPathNameByHandleW(file, wide, full + 1, 0) - full);
    line("exact.terminated", wide[full] == 0 && wide[full + 1] == 0x55);
    report("ansi", GetFinalPathNameByHandleA(file, narrow, ROOM, 0) - full);
    for (i = 0; i < ROOM; i++) narrow[i] = 0x55;
    report("ansi.short", GetFinalPathNameByHandleA(file, narrow, full, 0) - full);
    line("ansi.short.untouched", narrow[0] == 0x55);
    report("ansi.zero", GetFinalPathNameByHandleA(file, narrow, 0, 0) - full);
    report("ansi.null", GetFinalPathNameByHandleA(file, NULL, 0, 0) - full);
    report("none.short", GetFinalPathNameByHandleW(file, wide, 1, 4) - full);
    report("none.fit", GetFinalPathNameByHandleW(file, wide, ROOM, 4) - full);
    report("ansi.none.short", GetFinalPathNameByHandleA(file, narrow, 1, 4) - full);
    report("ansi.none.fit", GetFinalPathNameByHandleA(file, narrow, ROOM, 4) - full);
}

static void flags(HANDLE file) {
    static const DWORD FLAGS[] = {8, 4, 0x10, 0x100, 0x80000000u, 0x14, 3, 6};
    DWORD i, answer, plain;
    SetLastError(MARK);
    plain = GetFinalPathNameByHandleW(file, wide, ROOM, 0);
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        put("flags=");
        put_hex(FLAGS[i]);
        put("\r\n");
        SetLastError(MARK);
        answer = GetFinalPathNameByHandleW(file, wide, ROOM, FLAGS[i]);
        report(" answer", answer == 0 ? 0 : plain - answer);
    }
}

static void refused(const char *name, HANDLE handle) {
    DWORD answer;
    SetLastError(MARK);
    answer = GetFinalPathNameByHandleW(handle, wide, ROOM, 0);
    report(name, answer);
}

void entry(void) {
    static const unsigned short ROOT_PREFIX[] = {'\\', '\\', '?', '\\', 'C', ':', '\\'};
    HANDLE directory, file, root, event, reader = NULL, writer = NULL;
    DWORD answer, i, written = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("finalpath: start\r\n");
    CreateDirectoryA("MixedCase", NULL);
    file = CreateFileA("MixedCase\\File.TXT", GENERIC_WRITE, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, "x", 1, &written, NULL);
    CloseHandle(file);
    directory = open_at(".", BACKUP);
    SetLastError(MARK);
    base_length = GetFinalPathNameByHandleW(directory, base, ROOM, 0);
    line("current.verbatim", base_length > 6 && base[0] == '\\' && base[1] == '\\' && base[2] == '?' && base[3] == '\\' && base[5] == ':');
    file = open_at("mixedcase\\file.txt", 0x80);
    shown("file", file, 0);
    root = open_at("MIXEDCASE", BACKUP);
    shown("directory", root, 0);
    CloseHandle(root);
    sizes(file);
    flags(file);
    CloseHandle(file);
    root = open_at("C:\\", BACKUP);
    SetLastError(MARK);
    answer = GetFinalPathNameByHandleW(root, wide, ROOM, 0);
    for (i = 0; i < 7 && wide[i] == ROOT_PREFIX[i]; i++) {
    }
    line("root", answer == 7 && i == 7);
    CloseHandle(root);
    refused("invalid", (HANDLE)0x123456);
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    refused("event", event);
    CreatePipe(&reader, &writer, NULL, 0);
    refused("pipe", reader);
    CloseHandle(directory);
    put("finalpath: end\r\n");
    ExitProcess(42);
}
