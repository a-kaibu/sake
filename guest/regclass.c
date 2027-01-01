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
    static char buffer[320];
    DWORD length = room, subkeys = UNSET, longest = UNSET;
    fill(buffer, 320);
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
    static unsigned short buffer[320];
    DWORD length = room, longest = UNSET;
    fill((char *)buffer, 640);
    LONG result = RegQueryInfoKeyW(key, buffered ? buffer : 0, &length, 0, 0, 0, &longest, 0, 0, 0, 0, 0);
    put(label);
    number("answer", (DWORD)result);
    number("length", length);
    number("longest", longest);
    wides(buffer);
    put("\r\n");
}

static void list(const char *label, HANDLE key, DWORD index, DWORD room, int buffered) {
    char name[16];
    static char buffer[320];
    DWORD name_length = 16, length = room;
    fill(name, 16);
    fill(buffer, 320);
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
    unsigned short name[16];
    static unsigned short buffer[320];
    DWORD name_length = 16, length = room;
    fill((char *)name, 32);
    fill((char *)buffer, 640);
    LONG result = RegEnumKeyExW(key, index, name, &name_length, 0, buffered ? buffer : 0, &length, 0);
    put(label);
    number("answer", (DWORD)result);
    number("name", name_length);
    number("first", name[0]);
    number("length", length);
    wides(buffer);
    put("\r\n");
}

/* 入れ物の大きさを文字数の前後で変える。 */
static void sized(HANDLE key, HANDLE parent, DWORD room) {
    put("room");
    number("room", room);
    put("\r\n");
    query(" query.a", key, room, 1);
    query_wide(" query.w", key, room, 1);
    list(" list.a", parent, 0, room, 1);
    list_wide(" list.w", parent, 0, room, 1);
}

static void rooms(HANDLE root) {
    static const DWORD short_rooms[] = {1, 2, 3, 5, 9, 10, 11};
    static char longer[301];
    HANDLE under = 0, ten = 0, above = 0, three = 0, none = 0, z = 0, q = 0;
    for (int at = 0; at < 300; at++) longer[at] = (char)('a' + at % 26);
    made("rooms.make", root, "r", 0, &under);
    made("rooms.ten", under, "t", "0123456789", &ten);
    for (int at = 0; at < 7; at++) sized(ten, under, short_rooms[at]);
    RegCloseKey(ten);
    RegDeleteKeyA(under, "t");
    made("rooms.three", under, "t", "Ab\xe9", &three);
    sized(three, under, 0);
    sized(three, under, 1);
    sized(three, under, 2);
    RegCloseKey(three);
    RegDeleteKeyA(under, "t");
    made("rooms.long", under, "t", longer, &above);
    sized(above, under, 0);
    sized(above, under, 16);
    sized(above, under, 299);
    sized(above, under, 300);
    RegCloseKey(above);
    RegDeleteKeyA(under, "t");
    made("rooms.none", under, "t", 0, &none);
    sized(none, under, 1);
    sized(none, under, 0);
    RegCloseKey(none);
    RegDeleteKeyA(under, "t");
    RegCloseKey(under);
    RegDeleteKeyA(root, "r");

    made("keep.make", root, "z", 0, &z);
    made("keep.child", root, "z\\q", "K", &q);
    query("keep.parent", z, 16, 1);
    RegCloseKey(q);
    RegCloseKey(z);
    RegDeleteKeyA(root, "z\\q");
    RegDeleteKeyA(root, "z");
}

static void wide_limits(HANDLE root) {
    static const DWORD sizes[] = {0x7ffe, 0x7fff, 0x8000, 0xfffe, 0xffff, 0x10000};
    static const unsigned short name[] = {'h', 0};
    static unsigned short huge[0x10001];
    for (int at = 0; at < 6; at++) {
        HANDLE key = 0;
        DWORD disposition = UNSET, length = 0, longest = UNSET;
        for (DWORD i = 0; i < sizes[at]; i++) huge[i] = 'h';
        huge[sizes[at]] = 0;
        LONG result = RegCreateKeyExW(root, name, 0, huge, 0, KEY_ALL, 0, &key, &disposition);
        put("limit.w");
        number("size", sizes[at]);
        number("answer", (DWORD)result);
        number("disposition", disposition);
        if (result == 0) {
            number("query", (DWORD)RegQueryInfoKeyW(key, 0, &length, 0, 0, 0, &longest, 0, 0, 0, 0, 0));
            number("length", length);
            RegCloseKey(key);
            number("delete", (DWORD)RegDeleteKeyA(root, "h"));
        }
        put("\r\n");
    }
}

static void limits(HANDLE root) {
    static const DWORD sizes[] = {0xff, 0x100, 0x3fff, 0x4000, 0x7ffd, 0x7ffe, 0x7fff, 0x8000, 0xfffd, 0xfffe, 0xffff, 0x10000};
    static char huge[0x10001];
    char small[16];
    for (int at = 0; at < 12; at++) {
        HANDLE key = 0;
        DWORD disposition = UNSET, length = 0;
        for (DWORD i = 0; i < sizes[at]; i++) huge[i] = 'h';
        huge[sizes[at]] = 0;
        LONG result = RegCreateKeyExA(root, "h", 0, huge, 0, KEY_ALL, 0, &key, &disposition);
        put("limit");
        number("size", sizes[at]);
        number("answer", (DWORD)result);
        number("disposition", disposition);
        if (result == 0) {
            number("query", (DWORD)RegQueryInfoKeyA(key, 0, &length, 0, 0, 0, 0, 0, 0, 0, 0, 0));
            number("length", length);
            length = 16;
            number("null", (DWORD)RegQueryInfoKeyA(key, 0, &length, 0, 0, 0, 0, 0, 0, 0, 0, 0));
            number("length", length);
            length = 16;
            fill(small, 16);
            number("small", (DWORD)RegQueryInfoKeyA(key, small, &length, 0, 0, 0, 0, 0, 0, 0, 0, 0));
            number("length", length);
            narrow(small);
            RegCloseKey(key);
            number("delete", (DWORD)RegDeleteKeyA(root, "h"));
        }
        put("\r\n");
    }
}

/* 入れ物が足りないときに書く物は、クラスの長さで変わる。境目を探す。 */
static void thresholds(HANDLE root) {
    static const DWORD lengths[] = {12, 16, 20, 24, 28, 32, 40, 48, 56, 64, 80, 96, 100, 110, 120, 127, 128, 160, 200, 255, 256};
    static char text[301];
    HANDLE under = 0, key = 0;
    made("edge.make", root, "e", 0, &under);
    for (int at = 0; at < 21; at++) {
        DWORD size = lengths[at];
        for (DWORD i = 0; i < size; i++) text[i] = 'e';
        text[size] = 0;
        RegCreateKeyExA(under, "t", 0, text, 0, KEY_ALL, 0, &key, 0);
        put("edge");
        number("size", size);
        put("\r\n");
        query(" query.a", key, 5, 1);
        query(" query.a.exact", key, size, 1);
        query_wide(" query.w", key, 5, 1);
        query_wide(" query.w.exact", key, size, 1);
        list(" list.a", under, 0, 5, 1);
        list(" list.a.exact", under, 0, size, 1);
        list_wide(" list.w", under, 0, 5, 1);
        query(" query.a.zero", key, 0, 0);
        query_wide(" query.w.null", key, 0, 0);
        RegCloseKey(key);
        RegDeleteKeyA(under, "t");
    }
    RegCloseKey(under);
    RegDeleteKeyA(root, "e");
}

/* 名前の長さが `name` のキーで、返し方が変わるクラスの長さだけを書く。 */
static void boundary(HANDLE under, LPCSTR name) {
    static char text[401];
    static char bytes[400];
    static unsigned short units[400];
    static char listed[64];
    DWORD last = UNSET;
    for (DWORD size = 40; size <= 330; size++) {
        HANDLE key = 0;
        DWORD length, name_length = 64, flags = 0;
        for (DWORD i = 0; i < size; i++) text[i] = 'b';
        text[size] = 0;
        RegCreateKeyExA(under, name, 0, text, 0, KEY_ALL, 0, &key, 0);
        length = size;
        if (RegQueryInfoKeyW(key, units, &length, 0, 0, 0, 0, 0, 0, 0, 0, 0) == 122) flags |= 1;
        bytes[0] = 0x5a;
        length = 5;
        RegQueryInfoKeyA(key, bytes, &length, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        if (bytes[0] != 0x5a) flags |= 2;
        bytes[0] = 0x5a;
        length = 5;
        RegEnumKeyExA(under, 0, listed, &name_length, 0, bytes, &length, 0);
        if (bytes[0] != 0x5a) flags |= 4;
        if (flags != last) {
            put("boundary");
            number("size", size);
            number("flags", flags);
            put("\r\n");
            last = flags;
        }
        RegCloseKey(key);
        RegDeleteKeyA(under, name);
    }
}

static void bounds(HANDLE root) {
    HANDLE under = 0;
    made("bounds.make", root, "b", 0, &under);
    boundary(under, "t");
    boundary(under, "ttttttttttttttttttttt");
    RegCloseKey(under);
    RegDeleteKeyA(root, "b");
}

/* クラスの入れ物が NULL で長さだけを渡すときは、ほかに何を受け取るかで答えが変わる。 */
static void nameless(const char *label, HANDLE key, int wide_form, int keys_too, int longest_too) {
    DWORD length = 16, keys = UNSET, longest = UNSET;
    LONG result = wide_form
        ? RegQueryInfoKeyW(key, 0, &length, 0, keys_too ? &keys : 0, 0, longest_too ? &longest : 0, 0, 0, 0, 0, 0)
        : RegQueryInfoKeyA(key, 0, &length, 0, keys_too ? &keys : 0, 0, longest_too ? &longest : 0, 0, 0, 0, 0, 0);
    put(label);
    number("wide", (DWORD)wide_form);
    number("with", (DWORD)(keys_too | (longest_too << 1)));
    number("answer", (DWORD)result);
    number("length", length);
    put("\r\n");
}

static void absent(HANDLE root) {
    HANDLE key = 0;
    made("absent.make", root, "n", "Ab\xe9", &key);
    for (int form = 0; form < 8; form++) nameless("absent", key, form & 1, (form >> 1) & 1, (form >> 2) & 1);
    RegCloseKey(key);
    RegDeleteKeyA(root, "n");
}

/* 長いクラスでも、入れ物が足りていれば受け取れるか。 */
static void ample(HANDLE root) {
    static const DWORD lengths[] = {66, 67, 129, 130, 259, 260, 300};
    static char text[301];
    HANDLE under = 0, key = 0;
    made("ample.make", root, "m", 0, &under);
    for (int at = 0; at < 7; at++) {
        DWORD size = lengths[at];
        for (DWORD i = 0; i < size; i++) text[i] = 'm';
        text[size] = 0;
        RegCreateKeyExA(under, "t", 0, text, 0, KEY_ALL, 0, &key, 0);
        put("ample");
        number("size", size);
        put("\r\n");
        sized(key, under, size + 1);
        sized(key, under, 319);
        RegCloseKey(key);
        RegDeleteKeyA(under, "t");
    }
    RegCloseKey(under);
    RegDeleteKeyA(root, "m");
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
    rooms(root);
    limits(root);
    wide_limits(root);
    thresholds(root);
    bounds(root);
    ample(root);
    absent(root);
    RegCloseKey(root);
    RegDeleteKeyA(HKCU, ROOT);
    put("regclass: end\r\n");
    ExitProcess(42);
}
