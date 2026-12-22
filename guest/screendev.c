/*
 * 装置名を渡す EnumDisplaySettingsA と、プロセスの登録の設定 (ENUM_REGISTRY_SETTINGS) の縦断シナリオ (体験版 35b2 の Unity)。
 *
 * 画面の大きさと並びは機械で違うので、装置名なしの答えと同じかだけを書く。無い装置名は、答えと書いたかを書く。番号の順の
 * 設定が無いときの最後のエラーは実行ごとに違うので書かない。
 */
#include "out.h"

IMPORT BOOL WINAPI EnumDisplaySettingsA(const char *device, DWORD mode, void *devmode);

#define MARK 1234u
#define DEVMODE_SIZE 156u
#define CURRENT 0xFFFFFFFFu
#define REGISTRY 0xFFFFFFFEu

static unsigned char plain[DEVMODE_SIZE], named[DEVMODE_SIZE];

static DWORD ask_extra(const char *device, DWORD mode, unsigned char *into, unsigned char extra) {
    DWORD i;
    for (i = 0; i < DEVMODE_SIZE; i++) {
        into[i] = 0xCC;
    }
    into[36] = (unsigned char)DEVMODE_SIZE;
    into[37] = 0;
    into[38] = extra;
    into[39] = 0;
    SetLastError(MARK);
    return (DWORD)EnumDisplaySettingsA(device, mode, into);
}

static DWORD ask(const char *device, DWORD mode, unsigned char *into) {
    return ask_extra(device, mode, into, 0);
}

static DWORD dword_at(const unsigned char *bytes, DWORD offset) {
    return *(const DWORD *)(bytes + offset);
}

static DWORD touched(const unsigned char *bytes) {
    DWORD i;
    for (i = 0; i < DEVMODE_SIZE; i++) {
        if (i - 36 >= 4 && bytes[i] != 0xCC) {
            return 1;
        }
    }
    return 0;
}

static void one(const char *name, const char *device, DWORD mode) {
    DWORD expected = ask(NULL, mode, plain);
    DWORD got = ask(device, mode, named);
    DWORD error = GetLastError();
    DWORD same = 1, i;
    for (i = 0; i < DEVMODE_SIZE; i++) {
        same &= plain[i] == named[i];
    }
    put(name);
    put(" got=");
    put_hex(got);
    put(" as_null=");
    put_hex(got == expected);
    if (got != 0 || mode >= REGISTRY) {
        put(" error=");
        put_hex(error);
    }
    put(" same=");
    put_hex(same);
    put(" touched=");
    put_hex(touched(named));
    put(" size=");
    put_hex(dword_at(named, 36));
    put("\r\n");
}

/* ENUM_CURRENT_SETTINGS に近い番号の答えを今の設定と比べる (今の周波数は機械で違うので除く)。 */
static void near(DWORD mode) {
    DWORD got = ask(NULL, mode, named);
    DWORD i;
    ask(NULL, CURRENT, plain);
    put("near ");
    put_hex(mode);
    put(" got=");
    put_hex(got);
    put(" fields=");
    put_hex(dword_at(named, 40));
    put(" differs");
    for (i = 0; i < DEVMODE_SIZE; i += 4) {
        if (i != 120 && dword_at(plain, i) != dword_at(named, i)) {
            put(" ");
            put_hex(i);
        }
    }
    put("\r\n");
}

/* 書いた欄の生の値 (画面の大きさと周波数の他)。 */
static void raw(DWORD mode) {
    DWORD i;
    ask(NULL, mode, named);
    put("raw ");
    put_hex(mode);
    for (i = 0; i < DEVMODE_SIZE; i += 4) {
        if (i != 108 && i != 112 && (i != 120 || mode == 0xFFFFFFFDu)) {
            put(" ");
            put_hex(dword_at(named, i));
        }
    }
    put("\r\n");
}

/* dmDriverExtra (4) を渡した答えと、dmSize・dmDriverExtra の語とその後 (124 バイト目から)。 */
static void extra(const char *name, const char *device, DWORD mode) {
    put("extra ");
    put(name);
    put(" got=");
    put_hex(ask_extra(device, mode, named, 4));
    put(" size=");
    put_hex(dword_at(named, 36));
    put(" beyond=");
    put_hex(dword_at(named, 124));
    put("\r\n");
}

static void all(const char *title, const char *device) {
    put(title);
    put("\r\n");
    one("  current", device, CURRENT);
    one("  registry", device, REGISTRY);
    one("  first", device, 0);
    one("  third", device, 2);
    one("  beyond", device, 0x7FFFFFFF);
}

static DWORD compare(DWORD offset) {
    return dword_at(plain, offset) == dword_at(named, offset);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("screendev: start\r\n");
    /* 登録の設定を今の設定と比べる。 */
    line("current", ask(NULL, CURRENT, plain));
    line("registry", ask(NULL, REGISTRY, named));
    line("registry.error", GetLastError());
    line("registry.size", dword_at(named, 36));
    line("registry.fields", dword_at(named, 40));
    line("registry.x", dword_at(named, 44));
    line("registry.y", dword_at(named, 48));
    line("registry.orientation", dword_at(named, 52));
    line("registry.fixed", dword_at(named, 56));
    line("registry.same_bits", compare(104));
    line("registry.same_width", compare(108));
    line("registry.same_height", compare(112));
    line("registry.flags", dword_at(named, 116));
    line("registry.same_frequency", compare(120));
    put("registry.touched");
    for (i = 0; i < DEVMODE_SIZE; i += 4) {
        put(" ");
        put_hex(dword_at(named, i) != 0xCCCCCCCCu);
    }
    put("\r\n");
    for (i = 1; i <= 8; i++) {
        near(0u - i);
    }
    near(0x80000000u);
    raw(CURRENT);
    raw(REGISTRY);
    raw(0xFFFFFFFDu);
    raw(0);
    extra("current", NULL, CURRENT);
    extra("first", NULL, 0);
    extra("beyond", NULL, 0x7FFFFFFF);
    extra("missing", "\\\\.\\DISPLAY99", CURRENT);
    all("null", NULL);
    all("name", "\\\\.\\DISPLAY1");
    all("lower", "\\\\.\\display1");
    all("empty", "");
    all("bare", "DISPLAY1");
    all("trailing", "\\\\.\\DISPLAY1 ");
    all("monitor", "\\\\.\\DISPLAY1\\Monitor0");
    all("missing", "\\\\.\\DISPLAY99");
    all("other", "nothing");
    put("screendev: end\r\n");
    ExitProcess(42);
}
