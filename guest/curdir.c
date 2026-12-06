/*
 * 現在のディレクトリの縦断シナリオ (kernel32 の SetCurrentDirectoryA・GetCurrentDirectoryA)。NScripter の
 * C のランタイム (_chdir) は起動で実行ファイルのフォルダの名前から最後の `\` を消した名前 (根なら "C:") で
 * SetCurrentDirectoryA を呼び、GetCurrentDirectoryA で読み直す。
 *
 * 実機と sake で始めの現在のディレクトリは違う (CI は作業のフォルダ、sake は C:\) ので、名前そのものは書かず、
 * 始めの名前から作った期待の名前と同じかと、長さの関係を書く。
 *
 * - GetCurrentDirectoryA: 大きさ 0 と NULL、足りる・ちょうど・一つ足りない・1 の入れ物。最後のエラー。
 * - SetCurrentDirectoryA: "."・始めの完全な名前・"X:" (始めのドライブ)・下のディレクトリ (相対・区切りで終わる・
 *   "X:名前"・大文字の綴り)・".."・"\" (ドライブの根)。下へ移った後の相対名 (CreateFileA・GetFileAttributesA・
 *   GetFullPathNameA) が新しい現在のディレクトリから読まれるか。
 * - 失敗: 無いディレクトリ、途中が無い、ファイル、空の名前、使えない文字。失敗で現在のディレクトリが変わらないか。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *buffer);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT DWORD WINAPI GetFullPathNameA(LPCSTR name, DWORD size, char *buffer, char **file_part);

#define MARK 1234u
#define BIG 300u

static char start[BIG];
static DWORD start_length;
static char sub[BIG];
static char now[BIG];

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static DWORD same(const char *a, const char *b) {
    DWORD i = 0;
    while (a[i] != 0 && a[i] == b[i]) {
        i++;
    }
    return a[i] == b[i];
}

static void copy(char *to, const char *from) {
    DWORD i = 0;
    while (from[i] != 0) {
        to[i] = from[i];
        i++;
    }
    to[i] = 0;
}

static void append(char *to, const char *tail) {
    copy(to + length(to), tail);
}

/* 現在のディレクトリを読み、`want` と同じかを書く。 */
static void check(const char *name, const char *want) {
    DWORD n;
    SetLastError(MARK);
    n = GetCurrentDirectoryA(BIG, now);
    put(name);
    put(" length_matches=");
    put_hex(n == length(now));
    put(" same=");
    put_hex(same(now, want));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void change(const char *name, const char *path) {
    SetLastError(MARK);
    result(name, (DWORD)SetCurrentDirectoryA(path));
}

void entry(void) {
    char small[BIG];
    char drive[4];
    char drive_sub[BIG];
    char full[BIG];
    char *part = NULL;
    DWORD n;
    HANDLE file;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("curdir: start\r\n");

    SetLastError(MARK);
    start_length = GetCurrentDirectoryA(BIG, start);
    result("get.full", start_length == length(start));
    line("get.colon", start[1] == ':');
    SetLastError(MARK);
    n = GetCurrentDirectoryA(0, NULL);
    result("get.query", n == start_length + 1);
    small[0] = 'Z';
    SetLastError(MARK);
    n = GetCurrentDirectoryA(start_length, small);
    result("get.short", n == start_length + 1);
    line("get.short.untouched", small[0] == 'Z');
    SetLastError(MARK);
    n = GetCurrentDirectoryA(1, small);
    result("get.one", n == start_length + 1);
    line("get.one.untouched", small[0] == 'Z');
    SetLastError(MARK);
    n = GetCurrentDirectoryA(start_length + 1, small);
    result("get.exact", n == start_length);
    line("get.exact.same", same(small, start));

    change("set.dot", ".");
    check("set.dot.now", start);
    change("set.full", start);
    check("set.full.now", start);
    drive[0] = start[0];
    drive[1] = ':';
    drive[2] = 0;
    change("set.drive", drive);
    check("set.drive.now", start);

    copy(sub, start);
    if (sub[length(sub) - 1] != '\\') {
        append(sub, "\\");
    }
    append(sub, "curdir.sub");
    SetLastError(MARK);
    result("mkdir", (DWORD)CreateDirectoryA("curdir.sub", NULL));
    change("set.sub", "curdir.sub");
    check("set.sub.now", sub);
    change("sub.drive", drive);
    check("sub.drive.now", sub);
    SetLastError(MARK);
    file = CreateFileA("inner.txt", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    result("sub.create", file != INVALID_HANDLE_VALUE);
    if (file != INVALID_HANDLE_VALUE) {
        CloseHandle(file);
    }
    SetLastError(MARK);
    n = GetFullPathNameA("inner.txt", BIG, full, &part);
    result("sub.fullpath", n == length(full));
    copy(small, sub);
    append(small, "\\inner.txt");
    line("sub.fullpath.same", same(full, small));
    line("sub.fullpath.part", part == full + length(sub) + 1);
    change("sub.up", "..");
    check("sub.up.now", start);
    SetLastError(MARK);
    result("up.attr", GetFileAttributesA("curdir.sub\\inner.txt"));
    SetLastError(MARK);
    result("up.attr.here", GetFileAttributesA("inner.txt"));

    change("set.trailing", "curdir.sub\\");
    check("set.trailing.now", sub);
    change("trailing.up", "..");
    copy(drive_sub, drive);
    append(drive_sub, "curdir.sub");
    change("set.drive_sub", drive_sub);
    check("set.drive_sub.now", sub);
    change("drive_sub.up", "..");
    change("set.upper", "CURDIR.SUB");
    SetLastError(MARK);
    n = GetCurrentDirectoryA(BIG, now);
    result("set.upper.length", n == length(sub));
    put("set.upper.tail=");
    put(now + length(start) + (start[length(start) - 1] != '\\'));
    put("\r\n");
    change("upper.up", "..");
    check("upper.up.now", start);

    change("set.root", "\\");
    SetLastError(MARK);
    n = GetCurrentDirectoryA(BIG, now);
    result("set.root.length", n);
    put("set.root.tail=");
    put(now + 1);
    put("\r\n");
    change("root.back", start);
    check("root.back.now", start);

    change("fail.missing", "curdir.missing");
    change("fail.path", "curdir.missing\\deeper");
    SetLastError(MARK);
    file = CreateFileA("curdir.file", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    result("file.create", file != INVALID_HANDLE_VALUE);
    if (file != INVALID_HANDLE_VALUE) {
        CloseHandle(file);
    }
    change("fail.file", "curdir.file");
    change("fail.empty", "");
    change("fail.bad", "bad|name");
    check("fail.now", start);

    SetLastError(MARK);
    result("clean.inner", (DWORD)DeleteFileA("curdir.sub\\inner.txt"));
    SetLastError(MARK);
    result("clean.sub", (DWORD)RemoveDirectoryA("curdir.sub"));
    SetLastError(MARK);
    result("clean.file", (DWORD)DeleteFileA("curdir.file"));
    put("curdir: exit\r\n");
    ExitProcess(42);
}
