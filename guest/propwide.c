/*
 * ウィンドウの性質の UTF-16 の入口と列挙 (user32 の SetPropW・GetPropW・RemovePropW・EnumPropsA・EnumPropsW・EnumPropsExA・EnumPropsExW) の
 * 答えと最後のエラー。A と W の名前の行き来、大文字と小文字、アトムの名前、置き換え、列挙の順と、呼び返しに届く名前、途中で止めたとき、
 * 列挙の呼び返しが性質を外したとき、性質の無いウィンドウと無いウィンドウ。A の入口の誤った名前、名前とアトムを取り混ぜて付けて外したときに
 * グローバルのアトムに残る参照の数。番号 0xFFFF は、どの表でも生きていないアトム。
 */
#include "wintree.h"

typedef BOOL(CALLBACK *PROPENUMPROCA)(HWND, const char *, HANDLE);
typedef BOOL(CALLBACK *PROPENUMPROCW)(HWND, const unsigned short *, HANDLE);
typedef BOOL(CALLBACK *PROPENUMPROCEXA)(HWND, const char *, HANDLE, DWORD);
typedef BOOL(CALLBACK *PROPENUMPROCEXW)(HWND, const unsigned short *, HANDLE, DWORD);

IMPORT BOOL WINAPI SetPropA(HWND hwnd, const char *name, HANDLE value);
IMPORT BOOL WINAPI SetPropW(HWND hwnd, const unsigned short *name, HANDLE value);
IMPORT HANDLE WINAPI GetPropA(HWND hwnd, const char *name);
IMPORT HANDLE WINAPI GetPropW(HWND hwnd, const unsigned short *name);
IMPORT HANDLE WINAPI RemovePropA(HWND hwnd, const char *name);
IMPORT HANDLE WINAPI RemovePropW(HWND hwnd, const unsigned short *name);
IMPORT int WINAPI EnumPropsA(HWND hwnd, PROPENUMPROCA proc);
IMPORT int WINAPI EnumPropsW(HWND hwnd, PROPENUMPROCW proc);
IMPORT int WINAPI EnumPropsExA(HWND hwnd, PROPENUMPROCEXA proc, DWORD data);
IMPORT int WINAPI EnumPropsExW(HWND hwnd, PROPENUMPROCEXW proc, DWORD data);

typedef unsigned short WORD;
IMPORT WORD WINAPI GlobalAddAtomW(const unsigned short *name);
IMPORT WORD WINAPI GlobalFindAtomW(const unsigned short *name);
IMPORT WORD WINAPI GlobalDeleteAtom(WORD atom);

static int calls;
static int stop_after;
static const unsigned short *drop;

static void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static BOOL heard(HWND hwnd, HANDLE value) {
    put(" value=");
    put_hex((DWORD)value);
    put(" window=");
    put(named(hwnd));
    put("\r\n");
    calls++;
    if (drop != NULL) {
        RemovePropW(hwnd, drop);
        drop = NULL;
    }
    SetLastError(0x77);
    return calls == stop_after ? 0 : calls + 0x10;
}

static void spelled(const char *name) {
    put("  ansi");
    if ((DWORD)name < 0x10000u) {
        put(" atom");
        return;
    }
    for (; *name != 0; name++) {
        put(" ");
        put_hex((DWORD)(unsigned char)*name);
    }
}

static void spelled_wide(const unsigned short *name) {
    put("  wide");
    if ((DWORD)name < 0x10000u) {
        put(" atom");
        return;
    }
    for (; *name != 0; name++) {
        put(" ");
        put_hex(*name);
    }
}

static BOOL CALLBACK plain_ansi(HWND hwnd, const char *name, HANDLE value) {
    spelled(name);
    return heard(hwnd, value);
}

static BOOL CALLBACK plain_wide(HWND hwnd, const unsigned short *name, HANDLE value) {
    spelled_wide(name);
    return heard(hwnd, value);
}

static BOOL CALLBACK with_ansi(HWND hwnd, const char *name, HANDLE value, DWORD data) {
    spelled(name);
    put(" data=");
    put_hex(data);
    return heard(hwnd, value);
}

static BOOL CALLBACK with_wide(HWND hwnd, const unsigned short *name, HANDLE value, DWORD data) {
    spelled_wide(name);
    put(" data=");
    put_hex(data);
    return heard(hwnd, value);
}

static void every(const char *name, HWND hwnd, int stop) {
    put(name);
    put("\r\n");
    stop_after = stop;
    calls = 0;
    SetLastError(MARK);
    answer("  EnumPropsA", (DWORD)EnumPropsA(hwnd, plain_ansi));
    calls = 0;
    SetLastError(MARK);
    answer("  EnumPropsW", (DWORD)EnumPropsW(hwnd, plain_wide));
    calls = 0;
    SetLastError(MARK);
    answer("  EnumPropsExA", (DWORD)EnumPropsExA(hwnd, with_ansi, 0x55));
    calls = 0;
    SetLastError(MARK);
    answer("  EnumPropsExW", (DWORD)EnumPropsExW(hwnd, with_wide, 0x66));
}

static void set(const char *name, HWND hwnd, const unsigned short *key, DWORD value) {
    SetLastError(MARK);
    answer(name, (DWORD)SetPropW(hwnd, key, (HANDLE)value));
}

static void get(const char *name, HWND hwnd, const unsigned short *key) {
    SetLastError(MARK);
    answer(name, (DWORD)GetPropW(hwnd, key));
}

static void take(const char *name, HWND hwnd, const unsigned short *key) {
    SetLastError(MARK);
    answer(name, (DWORD)RemovePropW(hwnd, key));
}

static void set_ansi(const char *name, HWND hwnd, const char *key, DWORD value) {
    SetLastError(MARK);
    answer(name, (DWORD)SetPropA(hwnd, key, (HANDLE)value));
}

static void get_ansi(const char *name, HWND hwnd, const char *key) {
    SetLastError(MARK);
    answer(name, (DWORD)GetPropA(hwnd, key));
}

static void take_ansi(const char *name, HWND hwnd, const char *key) {
    SetLastError(MARK);
    answer(name, (DWORD)RemovePropA(hwnd, key));
}

/* グローバルのアトムの参照の数。数えるために全て減らす。 */
static void held(const char *name, const unsigned short *key) {
    WORD atom = GlobalFindAtomW(key);
    DWORD count = 0;
    while (atom != 0 && GlobalFindAtomW(key) == atom) {
        GlobalDeleteAtom(atom);
        count++;
    }
    put(name);
    put("=");
    put_hex(count);
    put("\r\n");
}

/* A の入口の誤った名前と、W の入口で外すときの誤った名前。 */
static void wrong_names(HWND top, const unsigned short *wide_long) {
    static char longest[257];
    int i;
    for (i = 0; i < 256; i++) {
        longest[i] = 'x';
    }
    set_ansi("ansi.set.empty", top, "", 1);
    set_ansi("ansi.set.null", top, NULL, 1);
    set_ansi("ansi.set.256", top, longest, 1);
    set_ansi("ansi.set.zero_atom", top, "#0", 1);
    set_ansi("ansi.set.gone", tree[GONE], "SakeAlpha", 1);
    get_ansi("ansi.get.none", top, "SakeNone");
    get_ansi("ansi.get.empty", top, "");
    get_ansi("ansi.get.null", top, NULL);
    get_ansi("ansi.get.256", top, longest);
    get_ansi("ansi.get.zero_atom", top, "#0");
    get_ansi("ansi.get.gone", tree[GONE], "SakeAlpha");
    take_ansi("ansi.remove.none", top, "SakeNone");
    take_ansi("ansi.remove.empty", top, "");
    take_ansi("ansi.remove.null", top, NULL);
    take_ansi("ansi.remove.256", top, longest);
    take_ansi("ansi.remove.zero_atom", top, "#0");
    take_ansi("ansi.remove.gone", tree[GONE], "SakeAlpha");
    set("wide.set.zero_atom", top, L"#0", 1);
    get("wide.get.zero_atom", top, L"#0");
    get("wide.get.256", top, wide_long);
    take("wide.remove.none", top, L"SakeNone");
    take("wide.remove.empty", top, L"");
    take("wide.remove.256", top, wide_long);
    take("wide.remove.zero_atom", top, L"#0");
}

/* 名前とアトムを取り混ぜて付けて外す。 */
static void mixed(HWND top) {
    WORD atom;
    set("mixed.name.set", top, L"SakeMixA", 1);
    take("mixed.name.by_atom", top, (const unsigned short *)(DWORD)GlobalFindAtomW(L"SakeMixA"));
    held("mixed.name.held", L"SakeMixA");
    atom = GlobalAddAtomW(L"SakeMixB");
    GlobalAddAtomW(L"SakeMixB");
    set("mixed.atom.set", top, (const unsigned short *)(DWORD)atom, 2);
    take("mixed.atom.by_name", top, L"SakeMixB");
    held("mixed.atom.held", L"SakeMixB");
    set("mixed.twice.set", top, L"SakeMixC", 3);
    set_ansi("mixed.twice.again", top, "SAKEMIXC", 4);
    take_ansi("mixed.twice.by_name", top, "SakeMixC");
    held("mixed.twice.held", L"SakeMixC");
}

void entry(void) {
    static unsigned short longest[257];
    HWND top;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    top = tree[TOP];
    put("propwide: start\r\n");
    every("empty", top, 0);
    set("set.alpha", top, L"SakeAlpha", 1);
    set("set.beta", top, L"SakeBeta", 2);
    set("set.kana", top, L"Sake\x3042\x00E9", 3);
    set("set.atom", top, (const unsigned short *)0x1234u, 4);
    SetLastError(MARK);
    answer("set.ansi", (DWORD)SetPropA(top, "SakeGamma", (HANDLE)5));
    every("five", top, 0);
    get("get.alpha", top, L"SakeAlpha");
    get("get.case", top, L"sAKEaLPHA");
    get("get.kana", top, L"Sake\x3042\x00E9");
    get("get.atom", top, (const unsigned short *)0x1234u);
    get("get.hash", top, L"#4660");
    get("get.gamma", top, L"SakeGamma");
    get("get.none", top, L"SakeNone");
    get("get.unset", tree[LONE], L"SakeAlpha");
    get("get.empty", top, L"");
    get("get.null", top, NULL);
    get("get.gone", tree[GONE], L"SakeAlpha");
    SetLastError(MARK);
    answer("ansi.alpha", (DWORD)GetPropA(top, "SAKEALPHA"));
    SetLastError(MARK);
    answer("ansi.atom", (DWORD)GetPropA(top, (const char *)0x1234u));
    set("set.replace", top, L"SAKEALPHA", 6);
    set("set.zero", top, L"SakeZero", 0);
    get("get.zero", top, L"SakeZero");
    set("set.empty", top, L"", 7);
    set("set.null", top, NULL, 8);
    set("set.big_atom", top, (const unsigned short *)0xFFFFu, 9);
    set("set.gone", tree[GONE], L"SakeAlpha", 10);
    for (i = 0; i < 256; i++) {
        longest[i] = 'x';
    }
    set("set.256", top, longest, 11);
    longest[255] = 0;
    set("set.255", tree[LONE], longest, 12);
    get("get.255", tree[LONE], longest);
    take("remove.255", tree[LONE], longest);
    every("after", top, 0);
    every("stopped", top, 2);
    drop = L"SakeBeta";
    every("dropped", top, 0);
    take("remove.alpha", top, L"sakealpha");
    take("remove.again", top, L"SakeAlpha");
    take("remove.gamma", top, L"SakeGamma");
    take("remove.atom", top, (const unsigned short *)0x1234u);
    take("remove.null", top, NULL);
    take("remove.gone", tree[GONE], L"SakeAlpha");
    every("rest", top, 0);
    take("remove.zero", top, L"SakeZero");
    take("remove.kana", top, L"Sake\x3042\x00E9");
    every("broken_only", top, 0);
    take("remove.big_atom", top, (const unsigned short *)0xFFFFu);
    every("emptied", top, 0);
    set("held.other", tree[LONE], L"SakeHeld", 20);
    set("held.first", top, L"SakeFirst", 21);
    set("held.own", top, L"SakeHeld", 22);
    set("held.last", top, L"SakeLast", 23);
    drop = L"SakeHeld";
    every("held_dropped", top, 0);
    every("gone", tree[GONE], 0);
    every("null", NULL, 0);
    longest[255] = 'x';
    wrong_names(top, longest);
    mixed(top);
    put("propwide: end\r\n");
    ExitProcess(42);
}
