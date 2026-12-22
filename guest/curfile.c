/*
 * ファイルのカーソルの縦断シナリオ (user32 の LoadCursorFromFileA)。Yuka の体験版 a3fd は GetTempFileNameA のファイルへ
 * 32x32 の 16 色の .cur (像が一つ、色の表 16 個、XOR と AND の面) を書き、読んだ後でファイルを消す。
 *
 * ハンドルの数値は書かず、NULL か、前に読んだハンドルと同じかだけを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

IMPORT HANDLE WINAPI LoadCursorFromFileA(LPCSTR name);
IMPORT HANDLE WINAPI SetCursor(HANDLE cursor);
IMPORT HANDLE WINAPI GetCursor(void);
IMPORT BOOL WINAPI DestroyCursor(HANDLE cursor);

#define MARK 1234u
#define PATH "sake_curfile.cur"

static unsigned char bytes[0x400];
static HANDLE before;

static void word(DWORD at, DWORD value) {
    bytes[at] = (unsigned char)value;
    bytes[at + 1] = (unsigned char)(value >> 8);
}

static void dword(DWORD at, DWORD value) {
    word(at, value);
    word(at + 2, value >> 16);
}

/* 32x32 の、画素あたり bits ビットのカーソル。戻り値はファイルの大きさ。 */
static DWORD build(DWORD kind, DWORD bits) {
    DWORD colors = 1u << bits;
    DWORD image = 40 + colors * 4 + 32 * 4 * bits + 32 * 4;
    DWORD i;
    for (i = 0; i < sizeof bytes; i++) {
        bytes[i] = 0;
    }
    word(2, kind);
    word(4, 1);
    bytes[6] = 32;
    bytes[7] = 32;
    bytes[8] = bits == 1 ? 2 : 16;
    word(10, 3);
    word(12, 5);
    dword(14, image);
    dword(18, 22);
    dword(22, 40);
    dword(26, 32);
    dword(30, 64);
    word(34, 1);
    word(36, bits);
    dword(42, 32 * 4 * bits + 32 * 4);
    for (i = 0; i < colors; i++) {
        dword(62 + i * 4, bits == 1 ? (i ? 0xFFFFFFu : 0) : i * 0x111111u);
    }
    for (i = 0; i < 32 * 4 * bits; i++) {
        bytes[62 + colors * 4 + i] = (unsigned char)(i * 7);
    }
    return 22 + image;
}

static void store(DWORD len) {
    DWORD written = 0;
    HANDLE file = CreateFileA(PATH, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x100, NULL);
    WriteFile(file, bytes, len, &written, NULL);
    CloseHandle(file);
}

static HANDLE load(const char *name, LPCSTR path) {
    HANDLE cursor;
    SetLastError(MARK);
    cursor = LoadCursorFromFileA(path);
    put(name);
    put("=");
    put_hex(cursor != NULL);
    put(" same=");
    put_hex(cursor != NULL && cursor == before);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    return cursor;
}

void entry(void) {
    HANDLE color;
    HANDLE again;
    HANDLE previous;
    HANDLE held;
    DWORD len;
    before = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    load("missing", "sake_curfile_none.cur");
    load("missing.directory", "sake_curfile_none\\a.cur");
    len = build(2, 4);
    store(len);
    color = load("color16", PATH);
    before = color;
    again = load("color16.again", PATH);
    SetLastError(MARK);
    line("delete_file", (DWORD)DeleteFileA(PATH));
    line("delete_file.error", GetLastError());
    SetLastError(MARK);
    previous = SetCursor(color);
    line("set.previous", previous != NULL && previous != color);
    line("set.error", GetLastError());
    line("get.is_color", GetCursor() == color);
    SetLastError(MARK);
    line("destroy.current", (DWORD)DestroyCursor(color));
    line("destroy.current.error", GetLastError());
    SetLastError(MARK);
    line("restore.is_color", SetCursor(previous) == color);
    line("restore.error", GetLastError());
    SetLastError(MARK);
    line("destroy.other", (DWORD)DestroyCursor(again));
    line("destroy.other.error", GetLastError());
    SetLastError(MARK);
    line("destroy.other.again", (DWORD)DestroyCursor(again));
    line("destroy.other.again.error", GetLastError());
    load("deleted", PATH);
    store(build(2, 1));
    load("mono", PATH);
    store(build(1, 4));
    load("icon", PATH);
    len = build(2, 4);
    store(0);
    load("empty", PATH);
    store(4);
    load("four", PATH);
    store(22);
    load("no_image", PATH);
    store(len - 1);
    load("one_short", PATH);
    for (len = 0; len < 64; len++) {
        bytes[len] = (unsigned char)(0x41 + len);
    }
    store(64);
    load("not_cursor", PATH);
    store(build(2, 4));
    held = CreateFileA(PATH, GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
    line("held", held != INVALID_HANDLE_VALUE);
    load("exclusive", PATH);
    CloseHandle(held);
    held = CreateFileA(PATH, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING, 0, NULL);
    line("held.write", held != INVALID_HANDLE_VALUE);
    load("write_open", PATH);
    CloseHandle(held);
    DeleteFileA(PATH);
    put("curfile: exit\r\n");
    ExitProcess(42);
}
