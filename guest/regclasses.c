/*
 * HKEY_CLASSES_ROOT (HKCU と HKLM の Software\Classes を重ねたキー) の読み書き・列挙・削除。
 * 試すキーは名前が sakeprobe. で始まり、終わりに消す。CI は管理者で、HKLM にも書ける。
 */
#include "out.h"

IMPORT LONG WINAPI RegCreateKeyExA(HANDLE key, LPCSTR name, DWORD reserved, LPCSTR class_name, DWORD options, DWORD access, LPVOID security, HANDLE *result, DWORD *disposition);
IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, LPCSTR name, DWORD options, DWORD access, HANDLE *result);
IMPORT LONG WINAPI RegSetValueExA(HANDLE key, LPCSTR name, DWORD reserved, DWORD type, const unsigned char *data, DWORD size);
IMPORT LONG WINAPI RegQueryValueExA(HANDLE key, LPCSTR name, DWORD *reserved, DWORD *type, unsigned char *data, DWORD *size);
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegDeleteValueA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegEnumKeyExA(HANDLE key, DWORD index, char *name, DWORD *size, DWORD *reserved, char *class_name, DWORD *class_size, LPVOID time);
IMPORT LONG WINAPI RegEnumValueA(HANDLE key, DWORD index, char *name, DWORD *size, DWORD *reserved, DWORD *type, unsigned char *data, DWORD *data_size);
IMPORT LONG WINAPI RegQueryInfoKeyA(HANDLE key, char *class_name, DWORD *class_size, DWORD *reserved, DWORD *keys, DWORD *max_key, DWORD *max_class, DWORD *values, DWORD *max_value, DWORD *max_data, DWORD *security, LPVOID time);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);

#define HKCR ((HANDLE)0x80000000u)
#define HKCU ((HANDLE)0x80000001u)
#define HKLM ((HANDLE)0x80000002u)
#define KEY_ALL 0xF003Fu
#define KEY_READ 0x20019u
#define REG_SZ 1u
#define CLASSES "Software\\Classes\\"

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static HANDLE made(HANDLE root, const char *name) {
    HANDLE key = 0;
    RegCreateKeyExA(root, name, 0, 0, 0, KEY_ALL, 0, &key, 0);
    return key;
}

static void stored(HANDLE key, const char *name, const char *value) {
    DWORD n = 0;
    while (value[n] != 0) {
        n++;
    }
    RegSetValueExA(key, name, 0, REG_SZ, (const unsigned char *)value, n + 1);
}

static void value(const char *label, HANDLE key, const char *name) {
    unsigned char data[64];
    DWORD size = sizeof(data), type = 0xeeeeeeeeu;
    LONG result = RegQueryValueExA(key, name, 0, &type, data, &size);
    put(label);
    number("answer", (DWORD)result);
    if (result == 0) {
        number("type", type);
        number("size", size);
        put(" data=");
        put((const char *)data);
    }
    put("\r\n");
}

/* root の下の name を開いて値 who を読む。 */
static void read(const char *label, HANDLE root, const char *name) {
    HANDLE key = 0;
    LONG result = RegOpenKeyExA(root, name, 0, KEY_READ, &key);
    put(label);
    number("open", (DWORD)result);
    put("\r\n");
    if (result == 0) {
        value(label, key, "who");
        RegCloseKey(key);
    }
}

static void listed(const char *label, HANDLE key) {
    char name[64];
    unsigned char data[64];
    DWORD keys = 0, longest = 0, values = 0, value_name = 0, data_size = 0;
    DWORD i;
    LONG result = RegQueryInfoKeyA(key, 0, 0, 0, &keys, &longest, 0, &values, &value_name, &data_size, 0, 0);
    put(label);
    number("info", (DWORD)result);
    number("keys", keys);
    number("longest", longest);
    number("values", values);
    number("name", value_name);
    number("data", data_size);
    put("\r\n");
    for (i = 0; i < 8; i++) {
        DWORD size = sizeof(name);
        result = RegEnumKeyExA(key, i, name, &size, 0, 0, 0, 0);
        put(label);
        number("key", (DWORD)result);
        if (result != 0) {
            put("\r\n");
            break;
        }
        put(" ");
        put(name);
        put("\r\n");
    }
    for (i = 0; i < 8; i++) {
        DWORD size = sizeof(name), length = sizeof(data);
        result = RegEnumValueA(key, i, name, &size, 0, 0, data, &length);
        put(label);
        number("value", (DWORD)result);
        if (result != 0) {
            put("\r\n");
            break;
        }
        put(" ");
        put(name);
        put(" ");
        put((const char *)data);
        put("\r\n");
    }
}

static void created(const char *label, const char *name) {
    HANDLE key = 0;
    DWORD disposition = 0xeeeeeeeeu;
    LONG result = RegCreateKeyExA(HKCR, name, 0, 0, 0, KEY_ALL, 0, &key, &disposition);
    put(label);
    number("answer", (DWORD)result);
    number("disposition", disposition);
    put("\r\n");
    if (result == 0) {
        stored(key, "who", "through");
        RegCloseKey(key);
    }
}

static void answered(const char *label, LONG result) {
    put(label);
    number("answer", (DWORD)result);
    put("\r\n");
}

static void both_sides(const char *label, const char *name) {
    char path[128];
    int n = 0, i;
    for (i = 0; CLASSES[i] != 0; i++) {
        path[n++] = CLASSES[i];
    }
    for (i = 0; name[i] != 0; i++) {
        path[n++] = name[i];
    }
    path[n] = 0;
    put(label);
    put("\r\n");
    read(" user", HKCU, path);
    read(" machine", HKLM, path);
    read(" merged", HKCR, name);
}

/* 上の名前を両方の側に一度作って消し、どちらの側にも無いことが分かる形から始める。 */
static void forgotten(void) {
    static const char *const roots[] = { "sakeprobe.u", "sakeprobe.m", "sakeprobe.b", "sakeprobe.new", "sakeprobe.o", "sakeprobe.uo", "sakeprobe.mo" };
    char path[64];
    int k, i, n;
    for (k = 0; k < 7; k++) {
        n = 0;
        for (i = 0; CLASSES[i] != 0; i++) {
            path[n++] = CLASSES[i];
        }
        for (i = 0; roots[k][i] != 0; i++) {
            path[n++] = roots[k][i];
        }
        path[n] = 0;
        RegCloseKey(made(HKCU, path));
        RegDeleteKeyA(HKCU, path);
        RegCloseKey(made(HKLM, path));
        RegDeleteKeyA(HKLM, path);
    }
}

/* 一時の計測: 二つの側の Software\\Classes の子の名前の全て。 */
static void names_of(const char *label, HANDLE root) {
    HANDLE key = 0;
    char name[256];
    DWORD i;
    answered(label, RegOpenKeyExA(root, "Software\\Classes", 0, KEY_READ, &key));
    for (i = 0; i < 20000; i++) {
        DWORD size = sizeof(name);
        if (RegEnumKeyExA(key, i, name, &size, 0, 0, 0, 0) != 0) {
            break;
        }
        put(label);
        put(" ");
        put(name);
        put("\r\n");
    }
    RegCloseKey(key);
}

static void cleared(void) {
    static const char *const names[] = {
        "sakeprobe.u\\onlyuser", "sakeprobe.u", "sakeprobe.m", "sakeprobe.b\\u", "sakeprobe.b\\m", "sakeprobe.b\\s", "sakeprobe.b",
        "sakeprobe.new", "sakeprobe.m\\child",
        "sakeprobe.o\\yy", "sakeprobe.o\\cc", "sakeprobe.o\\Bb\\deep", "sakeprobe.o\\Bb", "sakeprobe.o\\aa", "sakeprobe.o\\fresh", "sakeprobe.o",
        "sakeprobe.uo\\yy", "sakeprobe.uo\\aa\\new", "sakeprobe.uo\\aa", "sakeprobe.uo\\fresh", "sakeprobe.uo",
        "sakeprobe.mo\\yy", "sakeprobe.mo\\aa", "sakeprobe.mo",
    };
    char path[128];
    int k, i, n;
    for (k = 0; k < 24; k++) {
        RegDeleteKeyA(HKCR, names[k]);
        RegDeleteKeyA(HKCR, names[k]);
        n = 0;
        for (i = 0; CLASSES[i] != 0; i++) {
            path[n++] = CLASSES[i];
        }
        for (i = 0; names[k][i] != 0; i++) {
            path[n++] = names[k][i];
        }
        path[n] = 0;
        RegDeleteKeyA(HKCU, path);
        RegDeleteKeyA(HKLM, path);
    }
    forgotten();
}

/* 列挙の順、重ねたキーの取っ手の下の開き方と作り方、片側を後から作る・消すときの取っ手を見る。 */
static void more(void) {
    HANDLE user, machine, merged = 0, sub = 0;
    user = made(HKCU, CLASSES "sakeprobe.o");
    machine = made(HKLM, CLASSES "sakeprobe.o");
    stored(user, "zed", "u1");
    stored(user, "Apple", "u2");
    stored(machine, "mango", "m1");
    stored(machine, "beta", "m2");
    stored(machine, "apple", "m3");
    RegCloseKey(made(user, "yy"));
    RegCloseKey(made(machine, "Bb"));
    RegCloseKey(made(user, "cc"));
    RegCloseKey(made(machine, "YY"));
    RegCloseKey(made(machine, "aa"));
    answered("order.open", RegOpenKeyExA(HKCR, "SAKEPROBE.O", 0, KEY_ALL, &merged));
    listed("order", merged);
    value("order.apple", merged, "APPLE");

    answered("under.open", RegOpenKeyExA(merged, "Bb", 0, KEY_ALL, &sub));
    stored(sub, "who", "under");
    RegCloseKey(sub);
    both_sides("under.set", "sakeprobe.o\\Bb");
    RegCloseKey(made(merged, "fresh"));
    both_sides("under.made", "sakeprobe.o\\fresh");
    sub = made(merged, "Bb\\deep");
    stored(sub, "who", "deep");
    RegCloseKey(sub);
    both_sides("under.deep", "sakeprobe.o\\Bb\\deep");

    RegDeleteKeyA(HKCU, CLASSES "sakeprobe.o\\yy");
    RegDeleteKeyA(HKCU, CLASSES "sakeprobe.o\\cc");
    RegDeleteKeyA(HKCU, CLASSES "sakeprobe.o");
    value("user.gone.merged", merged, "beta");
    listed("user.gone", merged);
    RegCloseKey(merged);

    merged = 0;
    answered("later.open", RegOpenKeyExA(HKCR, "sakeprobe.o", 0, KEY_ALL, &merged));
    RegCloseKey(user);
    user = made(HKCU, CLASSES "sakeprobe.o");
    stored(user, "beta", "u3");
    value("later.beta", merged, "beta");
    stored(merged, "added", "where");
    value("later.user", user, "added");
    value("later.machine", machine, "added");
    RegDeleteKeyA(HKLM, CLASSES "sakeprobe.o\\Bb\\deep");
    RegDeleteKeyA(HKLM, CLASSES "sakeprobe.o\\Bb");
    RegDeleteKeyA(HKLM, CLASSES "sakeprobe.o\\YY");
    RegDeleteKeyA(HKLM, CLASSES "sakeprobe.o\\aa");
    RegDeleteKeyA(HKLM, CLASSES "sakeprobe.o\\fresh");
    RegDeleteKeyA(HKLM, CLASSES "sakeprobe.o");
    value("machine.gone", merged, "beta");
    stored(merged, "after", "x");
    value("machine.gone.user", user, "after");
    RegDeleteKeyA(HKCU, CLASSES "sakeprobe.o");
    value("all.gone", merged, "beta");
    RegCloseKey(merged);
    RegCloseKey(user);
    RegCloseKey(machine);

    merged = 0;
    answered("new.under.root", RegOpenKeyExA(HKCR, 0, 0, KEY_READ, &merged));
    answered("root.empty", RegOpenKeyExA(HKCR, "", 0, KEY_READ, &sub));
}

/* 片側だけのキーの並びの順、開いたときに両側にあったキーの片側を消すとき、後から作った側を消すとき、両側にある値を消すときを見る。 */
static void sides(void) {
    HANDLE user, machine, merged = 0, sub = 0;
    user = made(HKCU, CLASSES "sakeprobe.uo");
    stored(user, "zed", "1");
    stored(user, "Apple", "2");
    stored(user, "", "3");
    stored(user, "mango", "4");
    RegCloseKey(made(user, "yy"));
    RegCloseKey(made(user, "aa"));
    answered("uo.open", RegOpenKeyExA(HKCR, "sakeprobe.uo", 0, KEY_ALL, &merged));
    listed("uo", merged);
    sub = made(merged, "aa\\new");
    RegCloseKey(sub);
    both_sides("uo.made.deep", "sakeprobe.uo\\aa\\new");
    sub = made(merged, "fresh");
    RegCloseKey(sub);
    both_sides("uo.made", "sakeprobe.uo\\fresh");
    stored(merged, "added", "x");
    value("uo.set.user", user, "added");
    RegCloseKey(merged);
    RegCloseKey(user);

    machine = made(HKLM, CLASSES "sakeprobe.mo");
    stored(machine, "zed", "1");
    stored(machine, "Apple", "2");
    stored(machine, "", "3");
    stored(machine, "mango", "4");
    RegCloseKey(made(machine, "yy"));
    RegCloseKey(made(machine, "aa"));
    merged = 0;
    answered("mo.open", RegOpenKeyExA(HKCR, "sakeprobe.mo", 0, KEY_ALL, &merged));
    listed("mo", merged);
    user = made(HKCU, CLASSES "sakeprobe.mo");
    stored(user, "beta", "5");
    stored(user, "zed", "6");
    listed("mo.both", merged);
    answered("mo.delete.zed", RegDeleteValueA(merged, "zed"));
    value("mo.zed", merged, "zed");
    value("mo.zed.user", user, "zed");
    value("mo.zed.machine", machine, "zed");
    answered("mo.delete.missing", RegDeleteValueA(merged, "none"));
    RegDeleteKeyA(HKCU, CLASSES "sakeprobe.mo");
    value("mo.user.gone", merged, "Apple");
    listed("mo.user.gone", merged);
    RegCloseKey(merged);
    RegCloseKey(user);

    user = made(HKCU, CLASSES "sakeprobe.mo");
    stored(user, "beta", "7");
    merged = 0;
    answered("two.open", RegOpenKeyExA(HKCR, "sakeprobe.mo", 0, KEY_ALL, &merged));
    RegDeleteKeyA(HKLM, CLASSES "sakeprobe.mo\\yy");
    RegDeleteKeyA(HKLM, CLASSES "sakeprobe.mo\\aa");
    RegDeleteKeyA(HKLM, CLASSES "sakeprobe.mo");
    value("two.machine.gone", merged, "beta");
    value("two.machine.value", merged, "Apple");
    listed("two.machine.gone", merged);
    stored(merged, "after", "y");
    value("two.after.user", user, "after");
    RegCloseKey(merged);
    RegCloseKey(user);
    RegCloseKey(machine);
}

void entry(void) {
    HANDLE user, machine, merged, key;
    out = GetStdHandle((DWORD)-11);
    cleared();

    key = made(HKCU, CLASSES "sakeprobe.u");
    stored(key, "who", "user");
    RegCloseKey(key);
    RegCloseKey(made(HKCU, CLASSES "sakeprobe.u\\onlyuser"));
    key = made(HKLM, CLASSES "sakeprobe.m");
    stored(key, "who", "machine");
    RegCloseKey(key);
    user = made(HKCU, CLASSES "sakeprobe.b");
    stored(user, "who", "user");
    stored(user, "mine", "user-only");
    RegCloseKey(made(user, "u"));
    RegCloseKey(made(user, "s"));
    machine = made(HKLM, CLASSES "sakeprobe.b");
    stored(machine, "who", "machine");
    stored(machine, "theirs", "machine-only");
    RegCloseKey(made(machine, "m"));
    RegCloseKey(made(machine, "s"));

    read("open.u", HKCR, "sakeprobe.u");
    read("open.m", HKCR, "sakeprobe.m");
    read("open.b", HKCR, "sakeprobe.b");
    read("open.none", HKCR, "sakeprobe.none");
    merged = 0;
    answered("open.b.handle", RegOpenKeyExA(HKCR, "sakeprobe.b", 0, KEY_ALL, &merged));
    listed("merged", merged);
    value("merged.mine", merged, "mine");
    value("merged.theirs", merged, "theirs");

    created("create.new", "sakeprobe.new");
    both_sides("after.new", "sakeprobe.new");
    created("create.child", "sakeprobe.m\\child");
    both_sides("after.child", "sakeprobe.m\\child");
    created("create.again", "sakeprobe.m");

    stored(merged, "who", "rewritten");
    stored(merged, "fresh", "new-value");
    both_sides("after.set", "sakeprobe.b");
    value("user.fresh", user, "fresh");
    value("machine.fresh", machine, "fresh");
    answered("delete.value.theirs", RegDeleteValueA(merged, "theirs"));
    value("machine.theirs", machine, "theirs");

    key = 0;
    answered("open.m.write", RegOpenKeyExA(HKCR, "sakeprobe.m", 0, KEY_ALL, &key));
    stored(key, "who", "changed");
    both_sides("after.set.m", "sakeprobe.m");
    RegCloseKey(made(HKCU, CLASSES "sakeprobe.m"));
    value("held.m.before", key, "who");
    stored(key, "who", "changed-again");
    both_sides("after.shadow", "sakeprobe.m");
    RegCloseKey(key);

    answered("delete.b.busy", RegDeleteKeyA(HKCR, "sakeprobe.b"));
    answered("delete.b.u", RegDeleteKeyA(HKCR, "sakeprobe.b\\u"));
    answered("delete.b.s", RegDeleteKeyA(HKCR, "sakeprobe.b\\s"));
    both_sides("after.delete.s", "sakeprobe.b\\s");
    answered("delete.b.m", RegDeleteKeyA(HKCR, "sakeprobe.b\\m"));
    answered("delete.b.s.again", RegDeleteKeyA(HKCR, "sakeprobe.b\\s"));
    answered("delete.b", RegDeleteKeyA(HKCR, "sakeprobe.b"));
    both_sides("after.delete.b", "sakeprobe.b");
    value("merged.gone", merged, "who");
    listed("merged.after", merged);

    RegCloseKey(merged);
    RegCloseKey(user);
    RegCloseKey(machine);
    more();
    sides();
    cleared();
    names_of("classes.user", HKCU);
    names_of("classes.machine", HKLM);
    put("regclasses: end\r\n");
    ExitProcess(42);
}
