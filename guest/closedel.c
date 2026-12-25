/*
 * 閉じると消えるファイル (CreateFile の FILE_FLAG_DELETE_ON_CLOSE) の縦断シナリオ。共有の決まり、他のハンドルが残る間の名前、
 * 写したハンドル、移した名前、読み取り専用、写像の残る間を見る。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);
IMPORT BOOL WINAPI MoveFileA(LPCSTR from, LPCSTR to);
IMPORT BOOL WINAPI DuplicateHandle(HANDLE from, HANDLE handle, HANDLE to, HANDLE *made, DWORD access, BOOL inherit, DWORD options);
IMPORT HANDLE WINAPI CreateFileMappingA(HANDLE file, void *security, DWORD protect, DWORD high, DWORD low, LPCSTR name);
IMPORT void *WINAPI MapViewOfFile(HANDLE mapping, DWORD access, DWORD high, DWORD low, DWORD size);
IMPORT BOOL WINAPI UnmapViewOfFile(const void *view);
IMPORT HANDLE WINAPI FindFirstFileA(LPCSTR pattern, void *data);
IMPORT BOOL WINAPI FindClose(HANDLE find);

#define SENTINEL 0x1234u
#define BAD ((HANDLE)-1)
#define RW (GENERIC_READ | GENERIC_WRITE)
#define DELETE_ACCESS 0x10000u
#define DOC 0x04000080u
#define PLAIN 0x80u
#define S_R 1u
#define S_W 2u
#define S_D 4u
#define S_ALL 7u
#define MAKE 2u
#define EXISTING 3u
#define ALWAYS 4u

static const char *const NAME = "closedel.tmp";

static void result(const char *what, BOOL done) {
    DWORD error = GetLastError();
    put(what);
    line("", (DWORD)done);
    line(" error", error);
}

static HANDLE open(const char *what, const char *name, DWORD access, DWORD share, DWORD how, DWORD flags) {
    HANDLE file;
    SetLastError(SENTINEL);
    file = CreateFileA(name, access, share, NULL, how, flags, NULL);
    result(what, file != BAD);
    return file;
}

static void name_state(const char *what, const char *name) {
    static DWORD found[80];
    DWORD attributes;
    HANDLE find;
    SetLastError(SENTINEL);
    attributes = GetFileAttributesA(name);
    put(what);
    result(".attributes", attributes != 0xFFFFFFFFu);
    SetLastError(SENTINEL);
    find = FindFirstFileA(name, found);
    put(what);
    result(".find", find != BAD);
    if (find != BAD) {
        FindClose(find);
    }
}

static void shut(const char *what, HANDLE file) {
    SetLastError(SENTINEL);
    result(what, CloseHandle(file));
}

static void write_four(const char *what, HANDLE file) {
    DWORD count = 0;
    SetLastError(SENTINEL);
    result(what, WriteFile(file, "abcd", 4, &count, NULL));
    line(" count", count);
}

static void plain_file(const char *name) {
    HANDLE file = CreateFileA(name, RW, 0, NULL, MAKE, PLAIN, NULL);
    DWORD count = 0;
    WriteFile(file, "wxyz", 4, &count, NULL);
    CloseHandle(file);
}

void entry(void) {
    static const DWORD shares[] = {0, S_R, S_R | S_W, S_D, S_R | S_W | S_D};
    HANDLE a;
    HANDLE b;
    HANDLE map;
    HANDLE me = (HANDLE)-1;
    void *view;
    DWORD i;
    DWORD count;
    char text[8];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    DeleteFileA(NAME);

    a = open("alone", NAME, RW, 0, MAKE, DOC);
    write_four("alone.write", a);
    name_state("alone.open", NAME);
    shut("alone.close", a);
    name_state("alone.closed", NAME);

    a = open("missing", NAME, RW, S_ALL, EXISTING, DOC);

    plain_file(NAME);
    a = open("existing", NAME, GENERIC_READ, S_ALL, EXISTING, DOC);
    shut("existing.close", a);
    name_state("existing.closed", NAME);

    /* 先に DOC で開いたものへ、後から開く。 */
    for (i = 0; i < 5; i++) {
        put("second.");
        line("share", shares[i]);
        a = open("second.first", NAME, RW, S_ALL, MAKE, DOC);
        b = open("second.plain", NAME, GENERIC_READ, shares[i], EXISTING, PLAIN);
        if (b != BAD) {
            CloseHandle(b);
        }
        b = open("second.doc", NAME, GENERIC_READ, shares[i], EXISTING, DOC);
        if (b != BAD) {
            CloseHandle(b);
        }
        name_state("second.left", NAME);
        CloseHandle(a);
        name_state("second.gone", NAME);
    }
    /* 先に普通に開いたものへ、後から DOC で開く。 */
    for (i = 0; i < 5; i++) {
        put("first.");
        line("share", shares[i]);
        plain_file(NAME);
        a = open("first.plain", NAME, GENERIC_READ, shares[i], EXISTING, PLAIN);
        b = open("first.doc", NAME, GENERIC_READ, S_ALL, EXISTING, DOC);
        if (b != BAD) {
            CloseHandle(b);
        }
        name_state("first.left", NAME);
        CloseHandle(a);
        name_state("first.gone", NAME);
        DeleteFileA(NAME);
    }
    /* DOC のハンドルの共有が、後から開くものを断る。 */
    for (i = 0; i < 5; i++) {
        put("narrow.");
        line("share", shares[i]);
        a = open("narrow.first", NAME, RW, shares[i], MAKE, DOC);
        b = open("narrow.read", NAME, GENERIC_READ, S_ALL, EXISTING, PLAIN);
        if (b != BAD) {
            CloseHandle(b);
        }
        b = open("narrow.delete", NAME, DELETE_ACCESS, S_ALL, EXISTING, PLAIN);
        if (b != BAD) {
            CloseHandle(b);
        }
        if ((shares[i] & S_D) == 0) {
            SetLastError(SENTINEL);
            result("narrow.erase", DeleteFileA(NAME));
        }
        name_state("narrow.left", NAME);
        shut("narrow.close", a);
        name_state("narrow.gone", NAME);
    }

    /* 他のハンドルが残る間に DOC のハンドルを閉じる。 */
    a = open("pending.doc", NAME, RW, S_ALL, MAKE, DOC);
    write_four("pending.write", a);
    b = open("pending.other", NAME, RW, S_ALL, EXISTING, PLAIN);
    shut("pending.close", a);
    name_state("pending.name", NAME);
    count = 0;
    SetLastError(SENTINEL);
    result("pending.read", ReadFile(b, text, 4, &count, NULL));
    line(" count", count);
    write_four("pending.more", b);
    a = open("pending.again", NAME, GENERIC_READ, S_ALL, EXISTING, PLAIN);
    if (a != BAD) {
        CloseHandle(a);
    }
    a = open("pending.anew", NAME, RW, S_ALL, 1, PLAIN);
    if (a != BAD) {
        CloseHandle(a);
    }
    a = open("pending.attributes_only", NAME, 0, S_ALL, EXISTING, PLAIN);
    if (a != BAD) {
        CloseHandle(a);
    }
    SetLastError(SENTINEL);
    result("pending.erase", DeleteFileA(NAME));
    SetLastError(SENTINEL);
    result("pending.move", MoveFileA(NAME, "closedel.two"));
    SetLastError(SENTINEL);
    result("pending.set", SetFileAttributesA(NAME, 0x80));
    name_state("pending.renewed", NAME);
    shut("pending.last", b);
    name_state("pending.gone", NAME);
    DeleteFileA(NAME);

    /* 写したハンドルは同じ開き方を分け合う。 */
    a = open("twin", NAME, RW, S_ALL, MAKE, DOC);
    b = NULL;
    SetLastError(SENTINEL);
    result("twin.made", DuplicateHandle(me, a, me, &b, 0, FALSE, 2));
    shut("twin.close", a);
    name_state("twin.left", NAME);
    write_four("twin.write", b);
    shut("twin.last", b);
    name_state("twin.gone", NAME);

    /* 開いている間に移すと、移した先が消える。 */
    a = open("moved", NAME, RW, S_ALL, MAKE, DOC);
    SetLastError(SENTINEL);
    result("moved.move", MoveFileA(NAME, "closedel.two"));
    name_state("moved.old", NAME);
    name_state("moved.new", "closedel.two");
    shut("moved.close", a);
    name_state("moved.gone", "closedel.two");
    DeleteFileA(NAME);
    DeleteFileA("closedel.two");

    /* 読み取り専用。 */
    plain_file(NAME);
    SetFileAttributesA(NAME, 1);
    a = open("readonly", NAME, GENERIC_READ, S_ALL, EXISTING, DOC);
    if (a != BAD) {
        CloseHandle(a);
    }
    name_state("readonly.left", NAME);
    SetFileAttributesA(NAME, 0x80);
    DeleteFileA(NAME);
    a = open("readonly.made", NAME, RW, S_ALL, MAKE, DOC | 1);
    if (a != BAD) {
        CloseHandle(a);
    }
    name_state("readonly.made.left", NAME);
    SetFileAttributesA(NAME, 0x80);
    DeleteFileA(NAME);
    /* 在るファイルを、読み取り専用の属性を渡して開く。 */
    for (i = 1; i <= 4; i++) {
        plain_file(NAME);
        put("over.");
        line("how", i);
        a = open("over", NAME, RW, S_ALL, i, DOC | 1);
        if (a != BAD) {
            CloseHandle(a);
        }
        name_state("over.left", NAME);
        SetFileAttributesA(NAME, 0x80);
        DeleteFileA(NAME);
    }
    /* 開いてから読み取り専用にする。 */
    a = open("hardened", NAME, RW, S_ALL, MAKE, DOC);
    SetLastError(SENTINEL);
    result("hardened.set", SetFileAttributesA(NAME, 1));
    shut("hardened.close", a);
    name_state("hardened.left", NAME);
    SetFileAttributesA(NAME, 0x80);
    DeleteFileA(NAME);

    /* 写像の残る間に閉じる。 */
    a = open("mapped", NAME, RW, S_ALL, MAKE, DOC);
    write_four("mapped.write", a);
    map = CreateFileMappingA(a, NULL, 2, 0, 0, NULL);
    view = MapViewOfFile(map, 4, 0, 0, 0);
    shut("mapped.close", a);
    name_state("mapped.name", NAME);
    line("mapped.view", view != NULL ? *(DWORD *)view : 0);
    CloseHandle(map);
    name_state("mapped.view_only", NAME);
    UnmapViewOfFile(view);
    name_state("mapped.gone", NAME);
    DeleteFileA(NAME);

    /* 同じ名前を作り直す。 */
    a = open("remade", NAME, RW, 0, MAKE, DOC);
    CloseHandle(a);
    a = open("remade.plain", NAME, RW, 0, ALWAYS, PLAIN);
    CloseHandle(a);
    name_state("remade.left", NAME);
    DeleteFileA(NAME);
    ExitProcess(42);
}
