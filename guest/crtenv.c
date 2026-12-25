/*
 * msvcrt.dll の環境変数の関数 (getenv_s・_wgetenv・_wgetenv_s・_putenv・_putenv_s・_wputenv・_wputenv_s)。
 *
 * 一行は `札=答え印` の後に、書かれた物 (形は safecall.h)。環境の値は四つの所から読んで `環境{getenv _wgetenv GetEnvironmentVariableA _environ の数}` と
 * 書く (_environ と _wenviron の数は始まりとの差)。始めは _putenv で作った値だけを使う。
 * - get.名前.大きさ: getenv_s と _wgetenv_s。大きさ 0 から 6。
 * - put.*: 入れる・上書き・消す・無い物を消す・名前だけ・= で始まる物・= の無い物・空。
 * - keep.*: 前の getenv の番地が、上書きの後も同じ中身を指すか。OS の変数を直に変えた時に見えるか。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"

#define UNIT char
#define ROOM 8
#include "safecall.h"

typedef unsigned short WCHAR;
IMPORT int getenv_s(size_t *length, char *to, size_t size, const char *name);
IMPORT WCHAR *_wgetenv(const WCHAR *name);
IMPORT int _wgetenv_s(size_t *length, WCHAR *to, size_t size, const WCHAR *name);
IMPORT int _putenv(const char *text);
IMPORT int _putenv_s(const char *name, const char *value);
IMPORT int _wputenv(const WCHAR *text);
IMPORT int _wputenv_s(const WCHAR *name, const WCHAR *value);
IMPORT DWORD WINAPI GetEnvironmentVariableA(const char *name, char *to, DWORD size);
IMPORT BOOL WINAPI SetEnvironmentVariableA(const char *name, const char *value);

static WCHAR wide[ROOM + 1];
static WCHAR text[2][64];
static DWORD first_count;

static WCHAR *widen(DWORD at, const char *from) {
    DWORD i = 0;
    if (from == NULL) {
        return NULL;
    }
    do {
        text[at][i] = (WCHAR)(unsigned char)from[i];
    } while (from[i++] != 0);
    return text[at];
}

static DWORD count(void) {
    DWORD i = 0;
    while (_environ[i] != NULL) {
        i++;
    }
    return i;
}

static void add_wide(const WCHAR *from) {
    if (from == NULL) {
        add('-');
        return;
    }
    add('"');
    for (; *from != 0; from++) {
        if (*from < 0x7F) {
            add((char)*from);
        } else {
            add('{');
            add_number(*from);
            add('}');
        }
    }
    add('"');
}

static void add_narrow(const char *from) {
    if (from == NULL) {
        add('-');
        return;
    }
    add('"');
    for (; *from != 0; from++) {
        if ((unsigned char)*from < 0x7F) {
            add(*from);
        } else {
            add('{');
            add_number((unsigned char)*from);
            add('}');
        }
    }
    add('"');
}

/* 名前 `name` の値を、四つの所から。 */
static void seen(const char *name) {
    char value[64];
    DWORD got;
    add_text(" {");
    add_narrow(getenv(name));
    add(' ');
    add_wide(_wgetenv(widen(0, name)));
    add(' ');
    got = GetEnvironmentVariableA(name, value, sizeof value);
    add_narrow(got == 0 ? NULL : value);
    add(' ');
    add_number(count() - first_count);
    add('}');
}

static void put_one(const char *label, const char *pair, const char *name) {
    int got;
    begin();
    got = _putenv(pair);
    add_text("put.");
    add_text(label);
    add('=');
    add_number((DWORD)got);
    add_marks();
    seen(name);
    finish();
}

static void put_wide(const char *label, const char *pair, const char *name) {
    int got;
    WCHAR *made = widen(1, pair);
    begin();
    got = _wputenv(made);
    add_text("wput.");
    add_text(label);
    add('=');
    add_number((DWORD)got);
    add_marks();
    seen(name);
    finish();
}

static void put_pair(const char *label, const char *name, const char *value) {
    WCHAR *made;
    int got;
    begin();
    got = _putenv_s(name, value);
    add_text("puts.");
    add_text(label);
    add('=');
    add_number((DWORD)got);
    add_marks();
    seen(name);
    widen(0, name);
    made = widen(1, value);
    begin();
    got = _wputenv_s(text[0], made);
    add(' ');
    add_number((DWORD)got);
    add_marks();
    seen(name);
    finish();
}

static void gets(const char *name) {
    DWORD size, i;
    for (size = 0; size < 7; size++) {
        size_t length = 0x55;
        int got;
        for (i = 0; i < ROOM; i++) {
            buffer[i] = '~';
            wide[i] = '~';
        }
        begin();
        got = getenv_s(&length, buffer, size, name);
        add_text("get.");
        add_text(name);
        add('.');
        add_number(size);
        add('=');
        add_answer(got);
        add(' ');
        add_number(length);
        length = 0x55;
        widen(0, name);
        begin();
        got = _wgetenv_s(&length, wide, size, text[0]);
        add(' ');
        add_number((DWORD)got);
        add_marks();
        add(':');
        for (i = 0; i < ROOM; i++) {
            add(wide[i] == 0 ? '.' : (char)wide[i]);
        }
        add(' ');
        add_number(length);
        finish();
    }
}

static size_t needed;
static DWORD with_needed(int got) {
    add(' ');
    add_number(needed);
    add(':');
    add_units(buffer, ROOM);
    needed = 0x55;
    return (DWORD)got;
}

ROW(get_length, getenv_s(NULL, buffer, 8, "SAKEA"))
ROW(get_to, with_needed(getenv_s(&needed, NULL, 8, "SAKEA")))
ROW(get_to_none, with_needed(getenv_s(&needed, NULL, 0, "SAKEA")))
ROW(get_size, with_needed(getenv_s(&needed, buffer, 0, "SAKEA")))
ROW(get_name, with_needed(getenv_s(&needed, buffer, 8, NULL)))
ROW(get_name_none, with_needed(getenv_s(&needed, NULL, 0, NULL)))
ROW(wget_name, given(_wgetenv(NULL)))
ROW(wget_s_length, _wgetenv_s(NULL, wide, 8, text[0]))
ROW(wget_s_name, with_needed(_wgetenv_s(&needed, wide, 8, NULL)))
ROW(put_null, _putenv(NULL))
ROW(wput_null, _wputenv(NULL))
ROW(puts_name, _putenv_s(NULL, "x"))
ROW(puts_value, _putenv_s("SAKEB", NULL))
ROW(puts_empty_name, _putenv_s("", "x"))
ROW(puts_equal, _putenv_s("SA=KE", "x"))
ROW(puts_equal_first, _putenv_s("=SAKE", "x"))
ROW(wputs_name, _wputenv_s(NULL, text[1]))
ROW(wputs_value, _wputenv_s(text[1], NULL))
ROW(get_long, given(getenv("AAAAAAAAAA")))

static const Case CASES[] = {
    NAMED(get_length), NAMED(get_to), NAMED(get_to_none), NAMED(get_size), NAMED(get_name), NAMED(get_name_none), NAMED(wget_name), NAMED(wget_s_length), NAMED(wget_s_name), NAMED(put_null), NAMED(wput_null),
    NAMED(puts_name), NAMED(puts_value), NAMED(puts_empty_name), NAMED(puts_equal), NAMED(puts_equal_first), NAMED(wputs_name), NAMED(wputs_value), NAMED(get_long),
};

void entry(void) {
    void *watch;
    char *held;
    char pair[16] = "SAKEK=one";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtenv: start\r\n");
    first_count = count();
    watch = AddVectoredExceptionHandler(1, noticed);
    put_one("new", "SAKEA=abc", "SAKEA");
    put_one("over", "SAKEA=xyz", "SAKEA");
    put_one("case", "sakea=lower", "SAKEA");
    put_one("second", "SAKEAB=1", "SAKEAB");
    put_one("equal", "SAKEC=a=b", "SAKEC");
    put_one("space", "SAKED= x ", "SAKED");
    put_one("delete", "SAKEAB=", "SAKEAB");
    put_one("delete.again", "SAKEAB=", "SAKEAB");
    put_one("bare", "SAKEA", "SAKEA");
    put_one("empty", "", "SAKEA");
    put_one("first", "=SAKE=1", "=SAKE");
    put_one("high", "SAKEH=\xE9\x80", "SAKEH");
    put_wide("new", "SAKEW=abc", "SAKEW");
    put_wide("over", "SAKEA=wide", "SAKEA");
    put_wide("delete", "SAKEW=", "SAKEW");
    put_wide("bare", "SAKEA", "SAKEA");
    put_wide("empty", "", "SAKEA");
    put_wide("first", "=SAKE=2", "=SAKE");
    put_wide("high", "SAKEH=\xE9", "SAKEH");
    put_pair("new", "SAKEP", "abc");
    put_pair("equal", "SAKEP", "a=b");
    put_pair("delete", "SAKEP", "");
    _putenv("SAKEG=four");
    gets("SAKEG");
    gets("SAKENONE");
    /* 前の番地。 */
    _putenv(pair);
    held = getenv("SAKEK");
    pair[6] = 'X';
    add_text("keep.copy=");
    add_narrow(getenv("SAKEK"));
    finish();
    add_text("keep.same=");
    add_number((DWORD)(held == getenv("SAKEK")));
    finish();
    SetEnvironmentVariableA("SAKEK", "direct");
    add_text("keep.direct=");
    seen("SAKEK");
    finish();
    SetEnvironmentVariableA("SAKENEW", "direct");
    add_text("keep.unseen=");
    seen("SAKENEW");
    finish();
    /* ANSI のコードページに無い字。 */
    {
        static WCHAR exotic[] = {'S', 'A', 'K', 'E', 'U', '=', 0x3042, 'z', 0};
        static WCHAR exotic_name[] = {'S', 'A', 'K', 'E', 'U', 0};
        begin();
        add_text("wide.exotic=");
        add_number((DWORD)_wputenv(exotic));
        add_marks();
        add(' ');
        add_wide(_wgetenv(exotic_name));
        seen("SAKEU");
        finish();
    }
    RemoveVectoredExceptionHandler(watch);
    needed = 0x55;
    widen(0, "SAKEG");
    widen(1, "SAKEB");
    run_cases(CASES, sizeof(CASES) / sizeof(CASES[0]));
    put("crtenv: end\r\n");
    ExitProcess(42);
}
