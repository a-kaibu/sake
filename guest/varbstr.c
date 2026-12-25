/*
 * oleaut32 の、BSTR を作る関数 (VarBstrCat・VarBstrFromBool・VarBstrFromR8)。
 *
 * 一行は `名前=答え 最後のエラー (前に 1234)`、置き場所の番地が変わったか、BSTR のバイトの長さと中身。
 * - cat.左.右: NULL、空、奇数のバイトの長さ、中の 0。cat.same は左右が同じ BSTR、cat.over は置き場所に左の BSTR が在る時。
 * - bool.値.ロケール.旗 と r8.上.下.ロケール.旗。
 * - sep.*: 旗とロケールごとの、1.5 の小数点の文字 (sep.changed は VariantChangeTypeEx)。
 * - zero.*: 0.5 か -0.5 の、小数点の前の 0 を書かない旗。
 * - none.*: 置き場所が NULL の時。例外なら `raise=番号 番地`。行ごとに新しいスレッドで呼ぶ。
 */
#include "variant.h"

IMPORT HRESULT WINAPI VariantChangeTypeEx(VARIANT *to, const VARIANT *from, DWORD locale, unsigned short flags, VARTYPE type);
IMPORT HRESULT WINAPI VarBstrCat(WCHAR *left, WCHAR *right, WCHAR **to);
IMPORT HRESULT WINAPI VarBstrFromBool(DWORD value, DWORD locale, DWORD flags, WCHAR **to);
/* 倍精度の数は二語で渡す (積み方は同じ)。 */
IMPORT HRESULT WINAPI VarBstrFromR8(DWORD low, DWORD high, DWORD locale, DWORD flags, WCHAR **to);

#define ENGLISH 0x409u
/* LOCALE_RETURN_GENITIVE_NAMES。答えの終わりに決まっていない文字が付くので測らない。 */
#define GENITIVE 0x10000000u
#define UNTOUCHED ((WCHAR *)0x5A5A5A5A)

static void answer(HRESULT got, WCHAR *string) {
    add_answer(got);
    if (string == UNTOUCHED) {
        add_text(" untouched");
    } else if (string == NULL) {
        add_text(" null");
    } else {
        const unsigned char *at = (const unsigned char *)string;
        DWORD bytes = ((const DWORD *)string)[-1];
        DWORD i;
        add(' ');
        add_number(bytes);
        add_text(" :");
        for (i = 0; i < bytes + 2; i++) {
            add(' ');
            add_number(at[i]);
        }
        SysFreeString(string);
    }
    finish();
}

static void cat(void) {
    static const WCHAR ZERO[] = {'x', 0, 'y'};
    static const char *const NAMES[] = {"null", "empty", "ab", "odd1", "odd3", "zero"};
    WCHAR *strings[6];
    WCHAR *to;
    HRESULT got;
    int left;
    int right;
    strings[0] = NULL;
    strings[1] = SysAllocStringLen(ZERO, 0);
    strings[2] = SysAllocStringByteLen("a\0b\0", 4);
    strings[3] = SysAllocStringByteLen("Q", 1);
    strings[4] = SysAllocStringByteLen("RST", 3);
    strings[5] = SysAllocStringLen(ZERO, 3);
    for (left = 0; left < 6; left++) {
        for (right = 0; right < 6; right++) {
            add_text("cat.");
            add_text(NAMES[left]);
            add('.');
            add_text(NAMES[right]);
            to = UNTOUCHED;
            SetLastError(MARK);
            got = VarBstrCat(strings[left], strings[right], &to);
            answer(got, to);
        }
    }
    add_text("cat.over");
    to = strings[2];
    SetLastError(MARK);
    got = VarBstrCat(strings[2], strings[5], &to);
    answer(got, to);
    /* 置き場所の前の BSTR は残り、まだ読める。 */
    add_text("cat.over.old ");
    add_number(((const DWORD *)strings[2])[-1]);
    add(' ');
    add_number(strings[2][1]);
    finish();
    for (left = 1; left < 6; left++) {
        SysFreeString(strings[left]);
    }
}

static void truth(DWORD value, DWORD locale, DWORD flags) {
    WCHAR *to = UNTOUCHED;
    HRESULT got;
    add_text("bool.");
    add_number(value);
    add('.');
    add_number(locale);
    add('.');
    add_number(flags);
    SetLastError(MARK);
    got = VarBstrFromBool(value, locale, flags, &to);
    answer(got, to);
}

static void number(DWORD high, DWORD low, DWORD locale, DWORD flags) {
    WCHAR *to = UNTOUCHED;
    HRESULT got;
    add_text("r8.");
    add_number(high);
    add('.');
    add_number(low);
    add('.');
    add_number(locale);
    add('.');
    add_number(flags);
    SetLastError(MARK);
    got = VarBstrFromR8(low, high, locale, flags, &to);
    answer(got, to);
}

/* 1.5 の綴りの、始めの 1 と終わりの 5 を除いた文字。失敗は `#番号`。 */
static void separator(DWORD locale, DWORD flags) {
    WCHAR *to = UNTOUCHED;
    HRESULT got;
    DWORD i;
    SetLastError(MARK);
    got = VarBstrFromR8(0, 0x3FF80000, locale, flags, &to);
    add(' ');
    if (got != 0) {
        add('#');
        add_number((DWORD)got);
        add_error(GetLastError());
        return;
    }
    for (i = 1; i + 1 < ((const DWORD *)to)[-1] / 2; i++) {
        if (i != 1) {
            add('+');
        }
        add_number(to[i]);
    }
    SysFreeString(to);
}

/* 小数点の文字が `.` でない旗だけを `旗:文字` と書く。 */
static void listed(DWORD locale, DWORD flags) {
    WCHAR *to = UNTOUCHED;
    if (VarBstrFromR8(0, 0x3FF80000, locale, flags, &to) != 0) {
        add_text(" #");
        add_number(flags);
        return;
    }
    if (to[1] != '.') {
        add(' ');
        add_number(flags);
        add(':');
        add_number(to[1]);
    }
    SysFreeString(to);
}

/* 0.5 か -0.5 の綴りの、小数点の前の 0 が無いか。 */
static int bare(DWORD high, DWORD locale, DWORD flags) {
    WCHAR *to = NULL;
    int got;
    if (VarBstrFromR8(0, high, locale, flags, &to) != 0) {
        return -1;
    }
    got = to[high >> 31] != '0';
    SysFreeString(to);
    return got;
}

/* VariantChangeTypeEx の同じ旗の、小数点の文字。 */
static void changed_separator(DWORD locale, DWORD flags) {
    VARIANT from;
    VARIANT to;
    HRESULT got;
    set_variant(&from, 5, 0, 0x3FF80000);
    VariantInit(&to);
    got = VariantChangeTypeEx(&to, &from, locale, (unsigned short)flags, VT_BSTR);
    add(' ');
    if (got != 0) {
        add('#');
        add_number((DWORD)got);
        return;
    }
    add_number(((const WCHAR *)to.data[0])[1]);
    VariantClear(&to);
}

static void separators(void) {
    static const DWORD LANGUAGES[] = {ENGLISH, 0x411};
    static const DWORD ODD[] = {0, 0x400, 0x800};
    DWORD language, flags;
    for (language = 0; language < 2; language++) {
        /* 下の 16 ビット。ビット 1 から 3 は、どれを足しても同じ。 */
        for (flags = 0; flags < 16; flags++) {
            if (flags == 0) {
                add_text("sep.low.");
                add_number(LANGUAGES[language]);
            }
            separator(LANGUAGES[language], flags);
        }
        finish();
        add_text("sep.all.");
        add_number(LANGUAGES[language]);
        for (flags = 0; flags < 0x10000; flags += 16) {
            listed(LANGUAGES[language], flags);
            listed(LANGUAGES[language], flags | 1);
        }
        finish();
        add_text("sep.bits.");
        add_number(LANGUAGES[language]);
        for (flags = 0; flags < 32; flags++) {
            if (1u << flags == GENITIVE) {
                continue;
            }
            separator(LANGUAGES[language], 1u << flags);
        }
        finish();
        add_text("sep.both.");
        add_number(LANGUAGES[language]);
        for (flags = 0; flags < 32; flags++) {
            if (1u << flags == GENITIVE) {
                continue;
            }
            separator(LANGUAGES[language], 0x10u | 1u << flags);
        }
        finish();
        /* 小数点の前の 0 を書かない旗だけ。 */
        add_text("zero.plus.");
        add_number(LANGUAGES[language]);
        for (flags = 0; flags < 0x1080; flags++) {
            if (bare(0x3FE00000, LANGUAGES[language], flags) != 0) {
                add(' ');
                add_number(flags);
            }
            if (flags == 0x7F) {
                flags = 0xFFF;
            }
        }
        finish();
        add_text("zero.minus.");
        add_number(LANGUAGES[language]);
        for (flags = 0; flags < 0x80; flags++) {
            if (bare(0xBFE00000u, LANGUAGES[language], flags) != 0) {
                add(' ');
                add_number(flags);
            }
        }
        finish();
        add_text("zero.both.");
        add_number(LANGUAGES[language]);
        for (flags = 0; flags < 32; flags++) {
            if (1u << flags != GENITIVE && bare(0x3FE00000, LANGUAGES[language], 1u | 1u << flags) != 0) {
                add(' ');
                add_number(1u | 1u << flags);
            }
        }
        finish();
        add_text("sep.changed.");
        add_number(LANGUAGES[language]);
        for (flags = 0; flags < 0x80; flags++) {
            /* 種類の変わる時の 8 は、日時の暦の旗。 */
            if ((flags & 8) == 0) {
                changed_separator(LANGUAGES[language], flags);
            }
        }
        finish();
    }
    for (language = 0; language < sizeof ODD / sizeof ODD[0]; language++) {
        add_text("sep.locale.");
        add_number(ODD[language]);
        separator(ODD[language], 0);
        separator(ODD[language], 1);
        separator(ODD[language], 0x10);
        changed_separator(ODD[language], 0);
        finish();
        truth(0xFFFF, ODD[language], 0);
        truth(0xFFFF, ODD[language], 0x10);
    }
}

typedef struct {
    DWORD code;
    DWORD flags;
    void *next;
    void *address;
    DWORD count;
    DWORD information[15];
} ExceptionRecord;
typedef struct {
    ExceptionRecord *record;
    void *context;
} ExceptionPointers;
IMPORT void *WINAPI AddVectoredExceptionHandler(DWORD first, long(WINAPI *handler)(ExceptionPointers *));
IMPORT __declspec(noreturn) void WINAPI ExitThread(DWORD code);

static long WINAPI raised(ExceptionPointers *pointers) {
    add_text(" raise=");
    add_number(pointers->record->code);
    add(' ');
    add_number(pointers->record->information[1]);
    finish();
    ExitThread(1);
}

static HRESULT none_cat(void) {
    WCHAR *string = SysAllocStringByteLen("ab", 2);
    SetLastError(MARK);
    return VarBstrCat(string, string, NULL);
}
static HRESULT none_cat_null(void) {
    return VarBstrCat(NULL, NULL, NULL);
}
static HRESULT none_bool(void) {
    return VarBstrFromBool(0xFFFF, ENGLISH, 0, NULL);
}
static HRESULT none_r8(void) {
    return VarBstrFromR8(0, 0x3FF00000, ENGLISH, 0, NULL);
}

static const struct Case {
    const char *label;
    HRESULT (*call)(void);
} NONE[] = {{"none.cat", none_cat}, {"none.cat.null", none_cat_null}, {"none.bool", none_bool}, {"none.r8", none_r8}};

static DWORD WINAPI worker(LPVOID given) {
    const struct Case *none = given;
    add_text(none->label);
    SetLastError(MARK);
    add_answer(none->call());
    finish();
    return 0;
}

void entry(void) {
    static const DWORD LOCALES[] = {0, 0x400, 0x800, 0x409, 0x411};
    static const DWORD FLAGS[] = {0, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x12, 0x80000000u, 0x80000002u, 0x80000010u};
    static const DWORD VALUES[] = {0, 1, 2, 0xFFFF, 0x8000, 0x7FFF, 0x12340000, 0xFFFFFFFFu};
    static const DWORD REALS[][2] = {
        {0, 0},
        {0x80000000u, 0},
        {0x3FF00000, 0},
        {0xBFF80000u, 0},
        {0x3FB99999, 0x9999999Au},
        {0x3FD55555, 0x55555555},
        {0x40FE240C, 0x9FBE76C9},
        {0x42D6BCC4, 0x1E900000},
        {0x430C6BF5, 0x26340000},
        {0x4341C379, 0x37E08000},
        {0x7FEFFFFF, 0xFFFFFFFFu},
        {0, 1},
        {0x3F1A36E2, 0xEB1C432D},
        {0x7FF00000, 0},
        {0xFFF00000u, 0},
        {0x7FF80000, 0},
        {0xFFF80000u, 0},
    };
    /* 0、-0、無限、-無限、NaN、1.5e300、2.5e-300、5e20、0.5 を、小数点の文字が `,` の旗で。 */
    static const DWORD WITH_POINT[][2] = {{0, 0}, {0x80000000u, 0}, {0x7FF00000, 0}, {0xFFF00000u, 0}, {0xFFF80000u, 0}, {0x7E41EB2D, 0x6605980E}, {0x01CACE2F, 0x4AEB01A0}, {0x443B1AE4, 0xD6E2EF50}, {0x3FE00000, 0}};
    DWORD i;
    DWORD j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("varbstr: start\r\n");
    cat();
    for (i = 0; i < sizeof VALUES / sizeof VALUES[0]; i++) {
        truth(VALUES[i], ENGLISH, 0);
        truth(VALUES[i], ENGLISH, 2);
        truth(VALUES[i], ENGLISH, 0x10);
    }
    for (i = 0; i < sizeof LOCALES / sizeof LOCALES[0]; i++) {
        for (j = 0; j < sizeof FLAGS / sizeof FLAGS[0]; j++) {
            truth(0xFFFF, LOCALES[i], FLAGS[j]);
        }
        truth(0, LOCALES[i], 0x10);
    }
    for (i = 0; i < sizeof REALS / sizeof REALS[0]; i++) {
        number(REALS[i][0], REALS[i][1], ENGLISH, 0);
    }
    for (i = 0; i < sizeof WITH_POINT / sizeof WITH_POINT[0]; i++) {
        number(WITH_POINT[i][0], WITH_POINT[i][1], ENGLISH, 1);
    }
    for (i = 0; i < sizeof LOCALES / sizeof LOCALES[0]; i++) {
        number(0xC0934A45u, 0x6D5CFAAD, LOCALES[i], 0);
    }
    for (j = 0; j < sizeof FLAGS / sizeof FLAGS[0]; j++) {
        number(0xC0934A45u, 0x6D5CFAAD, ENGLISH, FLAGS[j]);
    }
    separators();
    AddVectoredExceptionHandler(1, raised);
    for (i = 0; i < sizeof NONE / sizeof NONE[0]; i++) {
        HANDLE thread = CreateThread(NULL, 0, worker, (void *)&NONE[i], 0, NULL);
        WaitForSingleObject(thread, 0xFFFFFFFFu);
        CloseHandle(thread);
    }
    put("varbstr: end\r\n");
    ExitProcess(42);
}
