/*
 * oleaut32 の VARIANT を空にする・写す関数 (VariantInit・VariantClear・VariantCopy・VariantCopyInd)。
 *
 * 一行は `名前=答え !最後のエラー <種類 予約の三語 中身の二語>`。間の `a+2`・`a-1` は、中身のオブジェクトの AddRef・Release。
 * 前もって予約の語は 1111・2222・3333、中身の上の語は 44444444。種類ごとの中身は、BSTR・オブジェクト・SAFEARRAY なら実物、他は
 * 88776655 (レコードは 0)。VT_CLSID (48) は、Windows の VariantClear が落ちるので測らない。
 * - clear.T: 種類 T の VariantClear。copy.T: 5 (double) の VARIANT への VariantCopy。ind.T: T|VT_BYREF の VariantCopyInd。
 * - over.*: 行き先が持つものを放す順。self.*: 自分への写し。null.*: 中身の無い (0 の) BSTR・オブジェクト・配列。
 */
#include "variant.h"

static Unknown object = {UNKNOWN, 'a', 1};
static Unknown other = {UNKNOWN, 'b', 1};
static const WCHAR TEXT[] = {'x', 0, 0x3042};

/* 種類 `type` (VT_BYREF を除く) の中身。 */
static DWORD holding(DWORD type) {
    if ((type & VT_ARRAY) != 0) {
        SAFEARRAY *array = SafeArrayCreateVector(3, 0, 2);
        return (DWORD)array;
    }
    switch (type & 0xFFFu) {
    case VT_BSTR:
        return (DWORD)SysAllocStringLen(TEXT, 3);
    case VT_DISPATCH:
    case VT_UNKNOWN:
        return (DWORD)&object;
    case VT_RECORD:
        return 0;
    default:
        return 0x88776655u;
    }
}

static void title(const char *kind, DWORD type) {
    add_text(kind);
    add('.');
    add_number(type);
}

static void clear(DWORD type) {
    VARIANT value;
    DWORD held = (type & VT_BYREF) != 0 ? 0x1000u : holding(type);
    set_variant(&value, type, held, 0x44444444u);
    if ((type & 0xFFFu) == VT_RECORD) {
        value.data[1] = 0;
    }
    object.count = 1;
    title("clear", type);
    SetLastError(MARK);
    add_answer(VariantClear(&value));
    add_variant(&value, held);
    finish();
}

static void copy(DWORD type) {
    VARIANT value;
    VARIANT to;
    DWORD held = (type & VT_BYREF) != 0 ? 0x1000u : holding(type);
    set_variant(&value, type, held, (type & 0xFFFu) == VT_RECORD ? 0 : 0x44444444u);
    set_variant(&to, 5, 0xEEEEEEEEu, 0xDDDDDDDDu);
    to.spare[0] = 0x7777;
    object.count = 1;
    title("copy", type);
    SetLastError(MARK);
    add_answer(VariantCopy(&to, &value));
    add_variant(&to, held);
    finish();
}

static void indirect(DWORD type) {
    VARIANT value;
    VARIANT to;
    DWORD place[4];
    DWORD held = holding(type);
    if ((type & (VT_ARRAY | 0xFFFu)) == VT_VARIANT) {
        set_variant((VARIANT *)place, VT_BSTR, holding(VT_BSTR), 0x55555555u);
        held = place[2];
    } else {
        place[0] = held;
        place[1] = (type & 0xFFFu) == VT_RECORD ? 0 : 0xCCBBAA99u;
        place[2] = 0x01020304u;
        place[3] = 0x05060708u;
    }
    set_variant(&value, type | VT_BYREF, (DWORD)place, 0x44444444u);
    if ((type & (VT_ARRAY | 0xFFFu)) == VT_RECORD) {
        value.data[0] = value.data[1] = 0;
    }
    set_variant(&to, 5, 0xEEEEEEEEu, 0xDDDDDDDDu);
    to.spare[0] = 0x7777;
    object.count = 1;
    title("ind", type);
    SetLastError(MARK);
    add_answer(VariantCopyInd(&to, &value));
    add_variant(&to, held);
    finish();
}

typedef HRESULT(WINAPI *Copy)(VARIANT *to, const VARIANT *from);

static void over(const char *label, Copy how, DWORD from, DWORD low, DWORD to_type, DWORD to_low) {
    VARIANT value;
    VARIANT to;
    set_variant(&value, from, low, 0x44444444u);
    set_variant(&to, to_type, to_low, 0x66666666u);
    object.count = other.count = 2;
    add_text(label);
    SetLastError(MARK);
    add_answer(how(&to, &value));
    add_variant(&to, low);
    finish();
}

static void self(const char *label, Copy how, DWORD type, DWORD low) {
    VARIANT value;
    set_variant(&value, type, low, 0x44444444u);
    object.count = 2;
    add_text(label);
    add('.');
    add_number(type);
    SetLastError(MARK);
    add_answer(how(&value, &value));
    add_variant(&value, low);
    finish();
}

/* 奇数のバイトの長さの BSTR の写し。 */
static void odd(const char *label, Copy how, DWORD kind) {
    VARIANT value;
    VARIANT to;
    WCHAR *text = SysAllocStringByteLen("abc", 3);
    set_variant(&value, kind, (kind & VT_BYREF) != 0 ? (DWORD)&text : (DWORD)text, 0);
    set_variant(&to, 0, 0, 0);
    add_text(label);
    SetLastError(MARK);
    add_answer(how(&to, &value));
    add_variant(&to, (DWORD)text);
    finish();
}

/* VARIANT を指す VARIANT。 */
static void nested(void) {
    VARIANT inner;
    VARIANT middle;
    VARIANT value;
    VARIANT to;
    long number = 0x12345678;
    set_variant(&inner, 3 | VT_BYREF, (DWORD)&number, 0x55555555u);
    set_variant(&value, VT_VARIANT | VT_BYREF, (DWORD)&inner, 0x44444444u);
    set_variant(&to, 5, 0xEEEEEEEEu, 0xDDDDDDDDu);
    add_text("nested.number");
    SetLastError(MARK);
    add_answer(VariantCopyInd(&to, &value));
    add_variant(&to, 0);
    finish();
    set_variant(&middle, VT_VARIANT | VT_BYREF, (DWORD)&inner, 0x55555555u);
    set_variant(&value, VT_VARIANT | VT_BYREF, (DWORD)&middle, 0x44444444u);
    set_variant(&to, 5, 0xEEEEEEEEu, 0xDDDDDDDDu);
    add_text("nested.twice");
    SetLastError(MARK);
    add_answer(VariantCopyInd(&to, &value));
    add_variant(&to, 0);
    finish();
    set_variant(&inner, VT_UNKNOWN, (DWORD)&object, 0x55555555u);
    set_variant(&value, VT_VARIANT | VT_BYREF, (DWORD)&inner, 0x44444444u);
    set_variant(&to, 5, 0xEEEEEEEEu, 0xDDDDDDDDu);
    object.count = 1;
    add_text("nested.object");
    SetLastError(MARK);
    add_answer(VariantCopyInd(&to, &value));
    add_variant(&to, (DWORD)&object);
    finish();
    set_variant(&inner, 0x55, 7, 0x55555555u);
    set_variant(&value, VT_VARIANT | VT_BYREF, (DWORD)&inner, 0x44444444u);
    set_variant(&to, 5, 0xEEEEEEEEu, 0xDDDDDDDDu);
    add_text("nested.bad");
    SetLastError(MARK);
    add_answer(VariantCopyInd(&to, &value));
    add_variant(&to, 0);
    finish();
}

/* 錠の掛かった配列は放せない。 */
static void locked(void) {
    VARIANT value;
    VARIANT to;
    SAFEARRAY *array = SafeArrayCreateVector(3, 0, 2);
    SafeArrayLock(array);
    set_variant(&value, VT_ARRAY | 3, (DWORD)array, 0x44444444u);
    add_text("locked.clear");
    SetLastError(MARK);
    add_answer(VariantClear(&value));
    add_variant(&value, (DWORD)array);
    finish();
    set_variant(&value, VT_ARRAY | 3, (DWORD)array, 0x44444444u);
    set_variant(&to, 3, 5, 6);
    add_text("locked.over");
    SetLastError(MARK);
    add_answer(VariantCopy(&value, &to));
    add_variant(&value, (DWORD)array);
    finish();
    set_variant(&to, 3, 5, 6);
    set_variant(&value, VT_ARRAY | 3, (DWORD)array, 0x44444444u);
    add_text("locked.from");
    SetLastError(MARK);
    add_answer(VariantCopy(&to, &value));
    add_variant(&to, (DWORD)array);
    add_text(" locks ");
    add_number(((SAFEARRAY *)to.data[0])->locks);
    finish();
}

void entry(void) {
    static const DWORD FLAGS[] = {0x1000, 0x2000, 0x3000, 0x4000, 0x5000, 0x6000, 0x8000, 0xC000};
    static const DWORD KINDS[] = {0, 1, 3, 8, 12, 13, 0x0F, 0x18, 0x24, 0x40, 0xFFF};
    VARIANT value;
    DWORD i;
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("varhold: start\r\n");
    set_variant(&value, 3, 1, 2);
    add_text("init");
    SetLastError(MARK);
    VariantInit(&value);
    add_answer(0);
    add_variant(&value, 0);
    finish();
    for (i = 0; i <= 0x4A; i++) {
        if (i == VT_CLSID) {
            continue;
        }
        clear(i);
        copy(i);
        indirect(i);
    }
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        indirect(FLAGS[i] | VT_ARRAY | 3);
        for (k = 0; k < sizeof KINDS / sizeof KINDS[0]; k++) {
            clear(FLAGS[i] | KINDS[k]);
            copy(FLAGS[i] | KINDS[k]);
            if ((FLAGS[i] & VT_ARRAY) == 0) {
                indirect(FLAGS[i] | KINDS[k]);
            }
        }
    }
    /* 配列と参照になる種類。 */
    for (i = 0; i < 3; i++) {
        static const DWORD WHOLE[3] = {VT_ARRAY, VT_BYREF, VT_ARRAY | VT_BYREF};
        add_text("kinds.");
        add_number(WHOLE[i]);
        add('=');
        for (k = 0; k < VT_CLSID; k++) {
            VARIANT to;
            set_variant(&value, WHOLE[i] | k, 0, 0);
            set_variant(&to, 0, 0, 0);
            if (VariantCopy(&to, &value) == 0) {
                add(' ');
                add_number(k);
            }
        }
        finish();
    }
    for (k = 0; k < sizeof KINDS / sizeof KINDS[0]; k++) {
        indirect(VT_ARRAY | KINDS[k]);
    }
    over("over.object", VariantCopy, VT_UNKNOWN, (DWORD)&object, VT_DISPATCH, (DWORD)&other);
    over("over.same", VariantCopy, VT_UNKNOWN, (DWORD)&object, VT_UNKNOWN, (DWORD)&object);
    over("over.number", VariantCopy, 3, 9, VT_UNKNOWN, (DWORD)&other);
    over("over.bad", VariantCopy, 0x55, 9, VT_UNKNOWN, (DWORD)&other);
    over("over.into.bad", VariantCopy, VT_UNKNOWN, (DWORD)&object, 0x55, 9);
    over("over.string", VariantCopy, 3, 9, VT_BSTR, holding(VT_BSTR));
    over("over.ind.object", VariantCopyInd, VT_UNKNOWN, (DWORD)&object, VT_DISPATCH, (DWORD)&other);
    over("over.ind.bad", VariantCopyInd, 0x55, 9, VT_UNKNOWN, (DWORD)&other);
    over("over.ind.into.bad", VariantCopyInd, VT_UNKNOWN, (DWORD)&object, 0x55, 9);
    self("self.copy", VariantCopy, 3, 9);
    self("self.copy", VariantCopy, VT_UNKNOWN, (DWORD)&object);
    self("self.copy", VariantCopy, 0x55, 9);
    self("self.ind", VariantCopyInd, 3, 9);
    self("self.ind", VariantCopyInd, VT_UNKNOWN, (DWORD)&object);
    self("self.ind", VariantCopyInd, 0x55, 9);
    k = 0x89ABCDEFu;
    self("self.ind", VariantCopyInd, 3 | VT_BYREF, (DWORD)&k);
    over("null.string", VariantCopy, VT_BSTR, 0, 3, 9);
    over("null.unknown", VariantCopy, VT_UNKNOWN, 0, 3, 9);
    over("null.dispatch", VariantCopy, VT_DISPATCH, 0, VT_UNKNOWN, 0);
    over("null.array", VariantCopy, VT_ARRAY | 3, 0, VT_ARRAY | 3, 0);
    {
        VARIANT record;
        VARIANT to;
        set_variant(&record, VT_RECORD | VT_BYREF, 0, 0);
        set_variant(&to, 5, 0xEEEEEEEEu, 0xDDDDDDDDu);
        to.spare[0] = 0x7777;
        add_text("null.record");
        SetLastError(MARK);
        add_answer(VariantCopy(&to, &record));
        add_variant(&to, 0);
        finish();
    }
    odd("odd.copy", VariantCopy, VT_BSTR);
    odd("odd.ind", VariantCopyInd, VT_BSTR | VT_BYREF);
    nested();
    locked();
    put("varhold: end\r\n");
    ExitProcess(42);
}
