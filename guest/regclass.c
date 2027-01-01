/*
 * クラスの名前を持つキー。RegCreateKeyExA・W で付けたクラスを、RegQueryInfoKey と RegEnumKeyEx がどう返すか。
 * 入れ物の大きさ (十分・文字数と同じ・0・NULL)、作り直し、途中のキー、255 文字を超えるクラス、最大の長さが縮むかを読む。
 */
#include "out.h"

typedef const unsigned short *WSTR;
typedef unsigned short *WOUT;
IMPORT LONG WINAPI RegCreateKeyExA(HANDLE key, LPCSTR name, DWORD reserved, LPCSTR class_name, DWORD options, DWORD access, LPVOID security, HANDLE *result, DWORD *disposition);
IMPORT LONG WINAPI RegCreateKeyExW(HANDLE key, WSTR name, DWORD reserved, WSTR class_name, DWORD options, DWORD access, LPVOID security, HANDLE *result, DWORD *disposition);
IMPORT LONG WINAPI RegQueryInfoKeyA(HANDLE key, char *class_name, DWORD *class_length, DWORD *reserved, DWORD *keys, DWORD *max_key, DWORD *max_class, DWORD *values, DWORD *max_name, DWORD *max_data, DWORD *security, void *written);
IMPORT LONG WINAPI RegQueryInfoKeyW(HANDLE key, WOUT class_name, DWORD *class_length, DWORD *reserved, DWORD *keys, DWORD *max_key, DWORD *max_class, DWORD *values, DWORD *max_name, DWORD *max_data, DWORD *security, void *written);
IMPORT LONG WINAPI RegEnumKeyExA(HANDLE key, DWORD index, char *name, DWORD *length, DWORD *reserved, char *class_name, DWORD *class_length, void *written);
IMPORT LONG WINAPI RegEnumKeyExW(HANDLE key, DWORD index, WOUT name, DWORD *length, DWORD *reserved, WOUT class_name, DWORD *class_length, void *written);
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);

#define HKCU ((HANDLE)0x80000001u)
#define KEY_ALL 0xF003Fu
#define ROOT "Software\\sake-regclass"
#define UNSET 0xeeeeeeeeu

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* 入れ物の先頭の 6 単位を、書かれていない所も分かるように読む。 */
static void narrow(const char *buffer) {
    put(" bytes");
    for (int at = 0; at < 6; at++) number("b", (DWORD)(unsigned char)buffer[at]);
}

static void wides(const unsigned short *buffer) {
    put(" units");
    for (int at = 0; at < 6; at++) number("u", buffer[at]);
}

static void fill(char *buffer, int size) {
    for (int at = 0; at < size; at++) buffer[at] = 0x5a;
}

static void made(const char *label, HANDLE parent, LPCSTR name, LPCSTR class_name, HANDLE *key) {
    DWORD disposition = UNSET;
    LONG result = RegCreateKeyExA(parent, name, 0, class_name, 0, KEY_ALL, 0, key, &disposition);
    put(label);
    number("answer", (DWORD)result);
    number("disposition", disposition);
    put("\r\n");
}

static void query(const char *label, HANDLE key, DWORD room, int buffered) {
    char buffer[16];
    DWORD length = room, subkeys = UNSET, longest = UNSET;
    fill(buffer, 16);
    LONG result = RegQueryInfoKeyA(key, buffered ? buffer : 0, &length, 0, &subkeys, 0, &longest, 0, 0, 0, 0, 0);
    put(label);
    number("answer", (DWORD)result);
    number("length", length);
    number("keys", subkeys);
    number("longest", longest);
    narrow(buffer);
    put("\r\n");
}

static void query_wide(const char *label, HANDLE key, DWORD room, int buffered) {
    unsigned short buffer[16];
    DWORD length = room, longest = UNSET;
    fill((char *)buffer, 32);
    LONG result = RegQueryInfoKeyW(key, buffered ? buffer : 0, &length, 0, 0, 0, &longest, 0, 0, 0, 0, 0);
    put(label);
    number("answer", (DWORD)result);
    number("length", length);
    number("longest", longest);
    wides(buffer);
    put("\r\n");
}

static void list(const char *label, HANDLE key, DWORD index, DWORD room, int buffered) {
    char name[16], buffer[16];
    DWORD name_length = 16, length = room;
    fill(name, 16);
    fill(buffer, 16);
    LONG result = RegEnumKeyExA(key, index, name, &name_length, 0, buffered ? buffer : 0, &length, 0);
    put(label);
    number("answer", (DWORD)result);
    number("name", name_length);
    number("first", (DWORD)(unsigned char)name[0]);
    number("length", length);
    narrow(buffer);
    put("\r\n");
}

static void list_wide(const char *label, HANDLE key, DWORD index, DWORD room, int buffered) {
    unsigned short name[16], buffer[16];
    DWORD name_length = 16, length = room;
    fill((char *)name, 32);
    fill((char *)buffer, 32);
    LONG result = RegEnumKeyExW(key, index, name, &name_length, 0, buffered ? buffer : 0, &length, 0);
    put(label);
    number("answer", (DWORD)result);
    number("name", name_length);
    number("first", name[0]);
    number("length", length);
    wides(buffer);
    put("\r\n");
}

void entry(void) {
    static const unsigned short wide_class[] = {'W', 0xe9, 0x3042, 0};
    static const unsigned short wide_name[] = {'w', 0};
    static char longer[301];
    HANDLE root = 0, a = 0, x = 0, y = 0, w = 0, l = 0, plain = 0, again = 0;
    DWORD disposition = UNSET;
    LONG result;
    out = GetStdHandle((DWORD)-11);
    for (int at = 0; at < 300; at++) longer[at] = 'c';
    made("make.root", HKCU, ROOT, 0, &root);
    made("make.a", root, "a", "Ab\xe9", &a);
    query("query.room", a, 16, 1);
    query("query.exact", a, 3, 1);
    query("query.terminated", a, 4, 1);
    query("query.zero", a, 0, 1);
    query("query.null", a, 16, 0);
    query_wide("query.w.room", a, 16, 1);
    query_wide("query.w.exact", a, 3, 1);
    query_wide("query.w.zero", a, 0, 1);
    query_wide("query.w.null", a, 16, 0);
    query("query.parent", root, 16, 1);

    list("list.room", root, 0, 16, 1);
    list("list.exact", root, 0, 3, 1);
    list("list.terminated", root, 0, 4, 1);
    list("list.zero", root, 0, 0, 1);
    list("list.null", root, 0, 16, 0);
    list_wide("list.w.room", root, 0, 16, 1);
    list_wide("list.w.exact", root, 0, 3, 1);
    list_wide("list.w.zero", root, 0, 0, 1);
    list_wide("list.w.null", root, 0, 16, 0);

    made("again.other", root, "a", "Zz", &again);
    query("again.query", again, 16, 1);
    RegCloseKey(again);

    made("path.make", root, "x\\y", "Q", &y);
    RegCreateKeyExA(root, "x", 0, 0, 0, KEY_ALL, 0, &x, 0);
    query("path.middle", x, 16, 1);
    query("path.last", y, 16, 1);

    result = RegCreateKeyExW(root, wide_name, 0, wide_class, 0, KEY_ALL, 0, &w, &disposition);
    put("wide.make");
    number("answer", (DWORD)result);
    number("disposition", disposition);
    put("\r\n");
    query_wide("wide.query.w", w, 16, 1);
    query("wide.query.a", w, 16, 1);

    made("plain.make", root, "p", "", &plain);
    query("plain.query", plain, 16, 1);
    query_wide("plain.query.w", plain, 16, 1);

    made("long.make", root, "l", longer, &l);
    query("long.query", l, 16, 1);
    query("long.parent", root, 16, 1);
    RegCloseKey(l);
    put("long.delete");
    number("answer", (DWORD)RegDeleteKeyA(root, "l"));
    put("\r\n");
    query("long.after", root, 16, 1);

    RegCloseKey(plain);
    RegCloseKey(w);
    RegCloseKey(y);
    RegCloseKey(x);
    RegCloseKey(a);
    RegDeleteKeyA(root, "a");
    RegDeleteKeyA(root, "x\\y");
    RegDeleteKeyA(root, "x");
    RegDeleteKeyA(root, "w");
    RegDeleteKeyA(root, "p");
    query("empty.parent", root, 16, 1);
    RegCloseKey(root);
    RegDeleteKeyA(HKCU, ROOT);
    put("regclass: end\r\n");
    ExitProcess(42);
}
