/*
 * A の版のレジストリの関数の、ASCII でない名前と文字列 (RegCreateKeyExA・RegOpenKeyExA・RegSetValueExA・RegQueryValueExA・
 * RegEnumKeyExA・RegEnumValueA・RegQueryInfoKeyA・RegDeleteValueA・RegDeleteKeyA)。日本語の題名の下に設定を書くゲームがある。
 *
 * 名前と文字列は ANSI のコードページのバイトで渡し、W の版で読んで変換の結果を確かめる。欧文の Windows (1252) と日本語の
 * Windows (932) で同じバイトを渡すので、932 の 2 バイト目が '\' の字と、切れた 1 バイト目も入れる。
 */
#include "out.h"

typedef const unsigned short *WSTR;
IMPORT LONG WINAPI RegCreateKeyExA(HANDLE key, LPCSTR name, DWORD reserved, LPCSTR class_name, DWORD options, DWORD access, LPVOID security, HANDLE *result, DWORD *disposition);
IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, LPCSTR name, DWORD options, DWORD access, HANDLE *result);
IMPORT LONG WINAPI RegSetValueExA(HANDLE key, LPCSTR name, DWORD reserved, DWORD type, const void *data, DWORD size);
IMPORT LONG WINAPI RegQueryValueExA(HANDLE key, LPCSTR name, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegQueryValueExW(HANDLE key, WSTR name, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegEnumKeyExA(HANDLE key, DWORD index, char *name, DWORD *length, DWORD *reserved, char *class_name, DWORD *class_length, void *written);
IMPORT LONG WINAPI RegEnumKeyExW(HANDLE key, DWORD index, unsigned short *name, DWORD *length, DWORD *reserved, unsigned short *class_name, DWORD *class_length, void *written);
IMPORT LONG WINAPI RegEnumValueA(HANDLE key, DWORD index, char *name, DWORD *length, DWORD *reserved, DWORD *type, unsigned char *data, DWORD *size);
IMPORT LONG WINAPI RegEnumValueW(HANDLE key, DWORD index, unsigned short *name, DWORD *length, DWORD *reserved, DWORD *type, unsigned char *data, DWORD *size);
IMPORT LONG WINAPI RegQueryInfoKeyA(HANDLE key, char *class_name, DWORD *class_length, DWORD *reserved, DWORD *keys, DWORD *max_key, DWORD *max_class, DWORD *values, DWORD *max_name, DWORD *max_data, DWORD *security, void *written);
IMPORT LONG WINAPI RegDeleteValueA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);

#define HKCU ((HANDLE)0x80000001u)
#define KEY_ALL 0xF003Fu
#define ROOT "Software\\sake-rega"

/* 体験版。932 の 2 バイト文字だけ。 */
#define TITLE "\x91\xcc\x8c\xb1\x94\xc5"
/* 表ソ。932 ではどちらも 2 バイト目が '\'。 */
#define SLASHED "\x95\x5c\x83\x5c"
/* 切れた 1 バイト目で終わる。 */
#define CUT "a\x81"
/* 半角カナと 1252 の未定義のバイト。 */
#define KANA "\xb1\xb2\x8d\x90"

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void row(const char *name, LONG result) {
    put(name);
    number("answer", (DWORD)result);
}

static void end(void) {
    put("\r\n");
}

static void dump(const unsigned char *data, DWORD size) {
    static const char digits[] = "0123456789abcdef";
    DWORD i;
    put(" data=");
    for (i = 0; i < size; i++) {
        char text[3];
        text[0] = digits[data[i] >> 4];
        text[1] = digits[data[i] & 15];
        text[2] = 0;
        put(text);
    }
}

static unsigned char bytes[96];

static void fill(void) {
    DWORD i;
    for (i = 0; i < sizeof bytes; i++) {
        bytes[i] = 0xCC;
    }
}

/* A の版の値の問い合わせ。`with_data` が 0 なら受け取り先は NULL。 */
static void query(const char *name, HANDLE key, LPCSTR value, DWORD room, int with_data) {
    DWORD type = 0xA5A5A5A5u, size = room;
    fill();
    row(name, RegQueryValueExA(key, value, NULL, &type, with_data ? bytes : NULL, &size));
    number("type", type);
    number("size", size);
    dump(bytes, 24);
    end();
}

static void query_wide(const char *name, HANDLE key, WSTR value) {
    DWORD type = 0xA5A5A5A5u, size = sizeof bytes;
    fill();
    row(name, RegQueryValueExW(key, value, NULL, &type, bytes, &size));
    number("type", type);
    number("size", size);
    dump(bytes, 32);
    end();
}

static void value(const char *name, HANDLE key, DWORD type, const char *data, DWORD size) {
    static const unsigned short V[] = {'v', 0};
    DWORD got = 0, length;
    put("set ");
    row(name, RegSetValueExA(key, "v", 0, type, data, size));
    end();
    query_wide(" wide", key, V);
    query(" size", key, "v", 0, 0);
    query(" all", key, "v", sizeof bytes, 1);
    RegQueryValueExA(key, "v", NULL, NULL, NULL, &got);
    length = got ? got - 1 : 0;
    query(" short", key, "v", length, 1);
}

static void enumerate(HANDLE key) {
    DWORD i;
    for (i = 0; i < 8; i++) {
        char name[32];
        unsigned short wide[32];
        DWORD length = sizeof name, wide_length = 32, at;
        LONG result;
        for (at = 0; at < sizeof name; at++) {
            name[at] = (char)0xCC;
        }
        result = RegEnumKeyExA(key, i, name, &length, NULL, NULL, NULL, NULL);
        row("enum.key", result);
        if (result != 0) {
            end();
            break;
        }
        number("length", length);
        dump((const unsigned char *)name, 16);
        if (RegEnumKeyExW(key, i, wide, &wide_length, NULL, NULL, NULL, NULL) == 0) {
            number("wide", wide_length);
            dump((const unsigned char *)wide, wide_length * 2);
        }
        end();
        /* 名前がちょうど入らない大きさ。 */
        length = length ? length : 1;
        for (at = 0; at < sizeof name; at++) {
            name[at] = (char)0xCC;
        }
        row(" short", RegEnumKeyExA(key, i, name, &length, NULL, NULL, NULL, NULL));
        number("length", length);
        dump((const unsigned char *)name, 16);
        end();
    }
    for (i = 0; i < 8; i++) {
        char name[32];
        DWORD length = sizeof name, type = 0, size = sizeof bytes, at;
        LONG result;
        for (at = 0; at < sizeof name; at++) {
            name[at] = (char)0xCC;
        }
        fill();
        result = RegEnumValueA(key, i, name, &length, NULL, &type, bytes, &size);
        row("enum.value", result);
        if (result != 0) {
            end();
            break;
        }
        number("length", length);
        dump((const unsigned char *)name, 16);
        number("type", type);
        number("size", size);
        dump(bytes, 16);
        end();
    }
}

static void information(const char *name, HANDLE key) {
    DWORD keys = 0, max_key = 0, values = 0, max_name = 0, max_data = 0;
    row(name, RegQueryInfoKeyA(key, NULL, NULL, NULL, &keys, &max_key, NULL, &values, &max_name, &max_data, NULL, NULL));
    number("keys", keys);
    number("max_key", max_key);
    number("values", values);
    number("max_name", max_name);
    number("max_data", max_data);
    end();
}

static HANDLE create(const char *name, HANDLE parent, LPCSTR path) {
    HANDLE key = NULL;
    DWORD disposition = 0;
    row(name, RegCreateKeyExA(parent, path, 0, NULL, 0, KEY_ALL, NULL, &key, &disposition));
    number("disposition", disposition);
    end();
    return key;
}

static void remove_key(const char *name, HANDLE parent, LPCSTR path) {
    row(name, RegDeleteKeyA(parent, path));
    end();
}

void entry(void) {
    HANDLE root, title, slashed, cut, kana, opened;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("regansi: start\r\n");
    root = create("root", HKCU, ROOT);
    title = create("create.title", root, TITLE);
    slashed = create("create.slashed", root, SLASHED);
    cut = create("create.cut", root, CUT);
    kana = create("create.kana", root, KANA);
    row("open.title", RegOpenKeyExA(HKCU, ROOT "\\" TITLE, 0, KEY_ALL, &opened));
    end();
    RegCloseKey(opened);
    value("sz", title, 1, TITLE "\0", 7);
    value("sz.unterminated", title, 1, TITLE, 6);
    value("sz.half", title, 1, TITLE, 3);
    value("sz.cut", title, 1, CUT "\0", 3);
    value("sz.kana", title, 1, KANA "\0", 5);
    value("expand", title, 2, "%x%" TITLE "\0", 10);
    value("multi", title, 7, TITLE "\0" SLASHED "\0\0", 13);
    value("binary", title, 3, TITLE, 6);
    value("empty", title, 1, "", 0);
    row("set.name", RegSetValueExA(title, TITLE, 0, 4, "\1\0\0\0", 4));
    end();
    row("set.name.slashed", RegSetValueExA(title, SLASHED, 0, 1, SLASHED "\0", 5));
    end();
    query("query.name", title, TITLE, sizeof bytes, 1);
    query("query.name.slashed", title, SLASHED, sizeof bytes, 1);
    enumerate(root);
    enumerate(title);
    information("info.root", root);
    information("info.title", title);
    row("delete.value", RegDeleteValueA(title, TITLE));
    end();
    row("delete.value.again", RegDeleteValueA(title, TITLE));
    end();
    RegCloseKey(title);
    RegCloseKey(slashed);
    RegCloseKey(cut);
    RegCloseKey(kana);
    remove_key("delete.title", root, TITLE);
    remove_key("delete.slashed", root, SLASHED);
    remove_key("delete.slashed.parent", root, "\x95");
    remove_key("delete.slashed.first", root, "\x95\x5c\x83");
    remove_key("delete.cut", root, CUT);
    remove_key("delete.kana", root, KANA);
    enumerate(root);
    RegCloseKey(root);
    remove_key("delete.root", HKCU, ROOT);
    put("regansi: end\r\n");
    ExitProcess(42);
}
