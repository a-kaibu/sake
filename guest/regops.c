/*
 * レジストリのキーを開く・作る・消す関数の縦断シナリオ (advapi32 の RegOpenKeyW・RegCreateKeyA・RegDeleteValueW・
 * RegDeleteKeyExA・RegDeleteKeyExW・RegDeleteTreeA・RegDeleteTreeW)。
 *
 * HKEY_CURRENT_USER\Software\SakeRegOps の下だけを使い、終わりに消す。答え (0 が成功) を書き、最後のエラーは
 * 前に置いた 1234 から変わったときだけ書く。キーがあるかは RegOpenKeyA の答え、値があるかは RegQueryValueExA の
 * 答えで確かめる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT LONG WINAPI RegOpenKeyA(HANDLE key, LPCSTR name, HANDLE *made);
IMPORT LONG WINAPI RegOpenKeyW(HANDLE key, const WCHAR *name, HANDLE *made);
IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, LPCSTR name, DWORD options, DWORD access, HANDLE *made);
IMPORT LONG WINAPI RegCreateKeyA(HANDLE key, LPCSTR name, HANDLE *made);
IMPORT LONG WINAPI RegCreateKeyW(HANDLE key, const WCHAR *name, HANDLE *made);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);
IMPORT LONG WINAPI RegQueryValueExA(HANDLE key, LPCSTR name, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegSetValueExA(HANDLE key, LPCSTR name, DWORD reserved, DWORD type, const void *data, DWORD size);
IMPORT LONG WINAPI RegDeleteValueW(HANDLE key, const WCHAR *name);
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegDeleteKeyExA(HANDLE key, LPCSTR name, DWORD access, DWORD reserved);
IMPORT LONG WINAPI RegDeleteKeyExW(HANDLE key, const WCHAR *name, DWORD access, DWORD reserved);
IMPORT LONG WINAPI RegDeleteTreeA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegDeleteTreeW(HANDLE key, const WCHAR *name);

#define MARK 1234u
#define USER ((HANDLE)0x80000001u)
#define KEEP ((HANDLE)0x5A5A5A5Au)
#define HOME "Software\\SakeRegOps"
#define KEY_READ 0x20019u
#define KEY_SET_VALUE 0x0002u
#define KEY_QUERY_VALUE 0x0001u
#define KEY_QUERY_SET 0x0003u
#define KEY_ENUMERATE 0x0008u

static HANDLE home;

static void answer(const char *name, LONG value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)value);
    if (error != MARK) {
        put(" last=");
        put_hex(error);
    }
    SetLastError(MARK);
}

static const WCHAR *widened(const char *text) {
    static WCHAR wide[64];
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        wide[i] = (unsigned char)text[i];
    }
    wide[i] = 0;
    return wide;
}

/* 受け取り先の様子: 変えていない・NULL・`from` と同じ・別のハンドル。 */
static void received(HANDLE made, HANDLE from) {
    put(made == KEEP ? " kept" : made == NULL ? " null" : made == from ? " same" : " new");
}

static void make(const char *path) {
    HANDLE key;
    RegCreateKeyA(home, path, &key);
    RegCloseKey(key);
    SetLastError(MARK);
}

static void exists(const char *path) {
    HANDLE key;
    LONG result = RegOpenKeyA(home, path, &key);
    if (result == 0) {
        RegCloseKey(key);
    }
    SetLastError(MARK);
    put(result == 0 ? " here" : " gone");
}

static void value(HANDLE key, const char *name) {
    DWORD size = 0;
    LONG result = RegQueryValueExA(key, name, NULL, NULL, NULL, &size);
    SetLastError(MARK);
    put(result == 0 ? " set" : " unset");
}

static void open_row(const char *name, HANDLE from, const char *path, int wide) {
    HANDLE made = KEEP;
    put(name);
    answer(wide ? " w" : " a", wide ? RegOpenKeyW(from, path == NULL ? NULL : widened(path), &made) : RegOpenKeyA(from, path, &made));
    received(made, from);
    if (made != KEEP && made != NULL && made != from) {
        RegCloseKey(made);
    }
    put("\r\n");
    SetLastError(MARK);
}

static void create_row(const char *name, HANDLE from, const char *path) {
    HANDLE made = KEEP;
    put(name);
    answer(" a", RegCreateKeyA(from, path, &made));
    received(made, from);
    if (made != KEEP && made != NULL && made != from) {
        RegCloseKey(made);
    }
    put("\r\n");
    SetLastError(MARK);
}

static void create_row_w(const char *name, HANDLE from, const char *path) {
    HANDLE made = KEEP;
    put(name);
    answer(" w", RegCreateKeyW(from, path == NULL ? NULL : widened(path), &made));
    received(made, from);
    if (made != KEEP && made != NULL && made != from) {
        RegCloseKey(made);
    }
    put("\r\n");
    SetLastError(MARK);
}

static void opening(void) {
    static const char *const PATHS[] = {"inner", "INNER\\deep", "inner\\", "none", "inner\\\\deep"};
    DWORD i;
    make("inner\\deep");
    for (i = 0; i < sizeof PATHS / sizeof PATHS[0]; i++) {
        open_row("open", home, PATHS[i], 1);
    }
    open_row("open root empty", USER, "", 1);
    open_row("open root null", USER, NULL, 1);
    open_row("open empty", home, "", 1);
    open_row("open null", home, NULL, 1);
    open_row("open empty", home, "", 0);
    open_row("open null", home, NULL, 0);
    open_row("open bad", KEEP, "inner", 1);
    create_row("create", home, "made\\here");
    create_row("create again", home, "Made\\Here");
    create_row("create root empty", USER, "");
    create_row("create empty", home, "");
    create_row("create null", home, NULL);
    create_row("create bad", KEEP, "x");
    create_row_w("create root empty", USER, "");
    create_row_w("create empty", home, "");
    create_row_w("create null", home, NULL);
    create_row_w("create bad", KEEP, "x");
    exists("made\\here");
    put("\r\n");
}

static void values(void) {
    HANDLE readonly;
    RegSetValueExA(home, "one", 0, 1, "a", 2);
    RegSetValueExA(home, "two", 0, 1, "b", 2);
    RegSetValueExA(home, NULL, 0, 1, "c", 2);
    SetLastError(MARK);
    answer("value", RegDeleteValueW(home, widened("ONE")));
    value(home, "one");
    value(home, "two");
    answer(" again", RegDeleteValueW(home, widened("one")));
    answer(" default", RegDeleteValueW(home, NULL));
    value(home, NULL);
    answer(" default again", RegDeleteValueW(home, widened("")));
    answer(" bad", RegDeleteValueW(KEEP, widened("two")));
    RegOpenKeyExA(home, NULL, 0, KEY_READ, &readonly);
    SetLastError(MARK);
    answer(" readonly", RegDeleteValueW(readonly, widened("two")));
    value(home, "two");
    RegCloseKey(readonly);
    put("\r\n");
    SetLastError(MARK);
}

/* `root` の下の `path` を消し、`left` があれば home の下に残ったかを書く。 */
static void delete_ex(const char *name, HANDLE root, const char *path, const char *left, DWORD access, DWORD reserved, int wide) {
    put(name);
    answer(wide ? " w" : " a", wide ? RegDeleteKeyExW(root, path == NULL ? NULL : widened(path), access, reserved) : RegDeleteKeyExA(root, path, access, reserved));
    if (left != NULL) {
        exists(left);
    }
    put("\r\n");
}

static void deleting(void) {
    static const DWORD ACCESSES[] = {0, 0x100, 0x200, 0x300, KEY_READ};
    DWORD wide;
    DWORD i;
    HANDLE key;
    for (wide = 0; wide < 2; wide++) {
        make("parent\\child");
        delete_ex("delete parent", home, "parent", "parent", 0, 0, (int)wide);
        delete_ex("delete none", home, "none", NULL, 0, 0, (int)wide);
        delete_ex("delete null", home, NULL, "parent", 0, 0, (int)wide);
        delete_ex("delete reserved", home, "parent\\child", "parent\\child", 0, 1, (int)wide);
        for (i = 0; i < sizeof ACCESSES / sizeof ACCESSES[0]; i++) {
            make("parent\\child");
            put_hex(ACCESSES[i]);
            delete_ex(" delete", USER, HOME "\\parent\\child", "parent\\child", ACCESSES[i], 0, (int)wide);
        }
        put("delete bad");
        answer(" w", wide ? RegDeleteKeyExW(KEEP, widened("parent"), 0, 0) : RegDeleteKeyExA(KEEP, "parent", 0, 0));
        put("\r\n");
        make("self");
        RegOpenKeyA(home, "self", &key);
        SetLastError(MARK);
        put("delete itself");
        answer(" w", wide ? RegDeleteKeyExW(key, widened(""), 0, 0) : RegDeleteKeyExA(key, "", 0, 0));
        exists("self");
        RegCloseKey(key);
        put("\r\n");
        SetLastError(MARK);
    }
}

static void fill(void) {
    HANDLE key;
    RegCreateKeyA(home, "tree\\one\\two", &key);
    RegSetValueExA(key, "deep", 0, 1, "d", 2);
    RegCloseKey(key);
    RegCreateKeyA(home, "tree\\three", &key);
    RegCloseKey(key);
    RegOpenKeyA(home, "tree", &key);
    RegSetValueExA(key, "x", 0, 1, "x", 2);
    RegSetValueExA(key, NULL, 0, 1, "y", 2);
    RegCloseKey(key);
    SetLastError(MARK);
}

/* 下のキーだけがあり値の無い木。 */
static void fill_bare(void) {
    RegDeleteTreeA(home, "tree");
    make("tree\\one\\two");
}

static void contents(void) {
    HANDLE key;
    exists("tree");
    if (RegOpenKeyA(home, "tree", &key) == 0) {
        value(key, "x");
        value(key, NULL);
        RegCloseKey(key);
        exists("tree\\one");
        exists("tree\\three");
    }
    SetLastError(MARK);
}

static void tree_row(const char *name, HANDLE from, const char *path, int wide) {
    put(name);
    answer(wide ? " w" : " a", wide ? RegDeleteTreeW(from, path == NULL ? NULL : widened(path)) : RegDeleteTreeA(from, path));
    contents();
    put("\r\n");
}

static void trees(void) {
    static const DWORD ACCESSES[] = {KEY_READ, KEY_SET_VALUE, KEY_QUERY_SET, KEY_QUERY_VALUE, KEY_ENUMERATE};
    DWORD wide;
    DWORD i;
    HANDLE key;
    for (wide = 0; wide < 2; wide++) {
        fill();
        tree_row("tree none", home, "none", (int)wide);
        tree_row("tree named", home, "tree", (int)wide);
        tree_row("tree gone", home, "tree", (int)wide);
        fill();
        RegOpenKeyA(home, "tree", &key);
        SetLastError(MARK);
        tree_row("tree null", key, NULL, (int)wide);
        fill();
        tree_row("tree empty", key, "", (int)wide);
        RegCloseKey(key);
        for (i = 0; i < sizeof ACCESSES / sizeof ACCESSES[0]; i++) {
            fill_bare();
            RegOpenKeyExA(home, "tree", 0, ACCESSES[i], &key);
            SetLastError(MARK);
            put_hex(ACCESSES[i]);
            tree_row(" bare tree", key, NULL, (int)wide);
            RegCloseKey(key);
            fill();
            RegOpenKeyExA(home, "tree", 0, ACCESSES[i], &key);
            SetLastError(MARK);
            put_hex(ACCESSES[i]);
            tree_row(" tree", key, NULL, (int)wide);
            RegCloseKey(key);
            RegDeleteTreeA(home, "tree");
            fill();
            RegOpenKeyExA(home, NULL, 0, ACCESSES[i], &key);
            SetLastError(MARK);
            put_hex(ACCESSES[i]);
            tree_row(" tree under", key, "tree", (int)wide);
            RegCloseKey(key);
        }
        tree_row("tree bad", KEEP, "tree", (int)wide);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("regops: start\r\n");
    RegDeleteTreeA(USER, HOME);
    RegCreateKeyA(USER, HOME, &home);
    SetLastError(MARK);
    opening();
    values();
    deleting();
    trees();
    RegCloseKey(home);
    RegDeleteTreeA(USER, HOME);
    put("regops: end\r\n");
    ExitProcess(42);
}
