/*
 * 現在のディレクトリを W 版で移る縦断シナリオ (kernel32 の SetCurrentDirectoryW)。体験版 (2008 年ごろ) は起動で
 * 実行ファイルのフォルダへ SetCurrentDirectoryW で移る。
 *
 * 始めの現在のディレクトリは実機と sake で違うので、名前そのものは書かず、始めの名前から作った期待の名前と同じかを書く。
 *
 * - rmdir.*: RemoveDirectoryW の答えと最後のエラー (前に 1234)。
 * - set.*: SetCurrentDirectoryW の答えと最後のエラー (前に 1234)。now.*: GetCurrentDirectoryA の名前が期待と同じか。
 *   下のディレクトリ (相対・区切りで終わる・大文字の綴り・日本語の名前)・".."・始めの完全な名前・"\"。
 * - fail.*: 無いディレクトリ、途中が無い、ファイル、空の名前、使えない文字。失敗で現在のディレクトリが変わらないか。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *buffer);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);
IMPORT BOOL WINAPI SetCurrentDirectoryW(const WCHAR *name);
IMPORT BOOL WINAPI CreateDirectoryW(const WCHAR *name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryW(const WCHAR *name);
IMPORT BOOL WINAPI RemoveDirectoryA(LPCSTR name);

#define MARK 1234u
#define BIG 600

static char start[BIG];
static char want[BIG];
static char now[BIG];
static WCHAR wide[BIG];

static DWORD same(const char *a, const char *b) {
    while (*a != 0 && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

static void copy(char *to, const char *from) {
    while (*from != 0) {
        *to++ = *from++;
    }
    *to = 0;
}

static const WCHAR *widen(const char *text) {
    int i = 0;
    while (text[i] != 0) {
        wide[i] = (WCHAR)(unsigned char)text[i];
        i++;
    }
    wide[i] = 0;
    return wide;
}

static void rmdir_w(const char *name, const WCHAR *path) {
    BOOL done;
    SetLastError(MARK);
    done = RemoveDirectoryW(path);
    put(name);
    put("=");
    put_hex((DWORD)done);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void change(const char *name, const WCHAR *path) {
    BOOL done;
    SetLastError(MARK);
    done = SetCurrentDirectoryW(path);
    put(name);
    put("=");
    put_hex((DWORD)done);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void check(const char *name, const char *expected) {
    GetCurrentDirectoryA(BIG, now);
    put(name);
    put(" same=");
    put_hex(same(now, expected));
    put("\r\n");
}

static void sub_of(const char *tail) {
    DWORD n;
    copy(want, start);
    n = length(want);
    if (want[n - 1] != '\\') {
        want[n++] = '\\';
    }
    copy(want + n, tail);
}

static const WCHAR kana[] = {0x3042, 0x3044, 0};

void entry(void) {
    HANDLE file;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("curdirw: start\r\n");
    GetCurrentDirectoryA(BIG, start);

    SetLastError(MARK);
    CreateDirectoryW(widen("cdw.sub"), NULL);
    change("set.sub", widen("cdw.sub"));
    sub_of("cdw.sub");
    check("now.sub", want);
    change("set.up", widen(".."));
    check("now.up", start);
    change("set.slash", widen("cdw.sub\\"));
    check("now.slash", want);
    change("set.full", widen(start));
    check("now.full", start);
    change("set.upper", widen("CDW.SUB"));
    sub_of("CDW.SUB");
    check("now.upper", want);
    change("set.back", widen(start));

    SetLastError(MARK);
    put("mkdir.kana=");
    put_hex((DWORD)CreateDirectoryW(kana, NULL));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    change("set.kana", kana);
    change("set.kana_back", widen(".."));
    check("now.kana_back", start);
    rmdir_w("rmdir.kana", kana);
    rmdir_w("rmdir.kana_again", kana);
    rmdir_w("rmdir.missing_parent", widen("cdw.none\\deeper"));

    file = CreateFileA("cdw.file", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        CloseHandle(file);
    }
    change("fail.missing", widen("cdw.none"));
    change("fail.path", widen("cdw.none\\deeper"));
    change("fail.file", widen("cdw.file"));
    change("fail.empty", widen(""));
    change("fail.char", widen("a<b"));
    check("now.after_fail", start);
    rmdir_w("rmdir.file", widen("cdw.file"));
    DeleteFileA("cdw.file");
    RemoveDirectoryA("cdw.sub");
    put("curdirw: exit\r\n");
    ExitProcess(42);
}
