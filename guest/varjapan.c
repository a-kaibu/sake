/*
 * oleaut32 の VariantChangeTypeEx の、日本語 (日本、0x411) のロケールでの答え。書き方は guest/varchange.h。
 *
 * - n.TEXT : 数の文字列から 3・5・6・14・11 へ。英語 (0x409) の答えも `en` の後に書く。
 * - d.TEXT : 日時の文字列から 7 へ。英語の答えも `en` の後に書く。
 * - y.TEXT : 年の無い日付。guest/varyear.h の形で、日本語、英語の順に書く。
 * - to.T.H:L.F: 種類 T の値から、旗 F で文字列へ。
 */
#include "varyear.h"

#define JAPANESE 0x411u

static DWORD count_of(const WCHAR *units) {
    DWORD i = 0;
    while (units[i] != 0) {
        i++;
    }
    return i;
}

static void number(const WCHAR *units) {
    static const unsigned char TYPES[] = {3, 5, 6, 11, 14};
    VARIANT value;
    DWORD i;
    add_text("n.");
    add_units(units, count_of(units));
    set_variant(&value, VT_BSTR, (DWORD)SysAllocStringLen(units, count_of(units)), 0);
    for (i = 0; i < sizeof TYPES; i++) {
        changed_in(JAPANESE, &value, 0, TYPES[i]);
    }
    add_text(" en");
    changed(&value, 0, 5);
    changed(&value, 0, 11);
    changed_in(JAPANESE, &value, 0x10, 11);
    finish();
    VariantClear(&value);
}

static void day(const WCHAR *units) {
    VARIANT value;
    add_text("d.");
    add_units(units, count_of(units));
    set_variant(&value, VT_BSTR, (DWORD)SysAllocStringLen(units, count_of(units)), 0);
    changed_in(JAPANESE, &value, 0, 7);
    add_text(" en");
    changed(&value, 0, 7);
    finish();
    VariantClear(&value);
}

static HRESULT day_in(DWORD locale, const WCHAR *units, VARIANT *to) {
    VARIANT value;
    HRESULT got;
    set_variant(&value, VT_BSTR, (DWORD)SysAllocStringLen(units, count_of(units)), 0);
    VariantInit(to);
    got = VariantChangeTypeEx(to, &value, locale, 0, 7);
    VariantClear(&value);
    return got;
}

/* `settled` なら、日本語の答えは年が決まるので元の値のまま書く。 */
static void yearless(const WCHAR *units, int settled) {
    static const DWORD LOCALES[] = {JAPANESE, ENGLISH};
    VARIANT base;
    DWORD i;
    day_in(ENGLISH, L"1/1", &base);
    add_text("y.");
    add_units(units, count_of(units));
    for (i = 0; i < 2; i++) {
        VARIANT to;
        HRESULT got = day_in(LOCALES[i], units, &to);
        add(' ');
        if (settled && LOCALES[i] == JAPANESE) {
            add_changed(got, &to, 0);
        } else {
            add_this_year(got, &to, &base, 0);
        }
    }
    finish();
}

static void to_text(DWORD type, DWORD high, DWORD low, unsigned short flags) {
    VARIANT value;
    set_variant(&value, type, low, high);
    add_text("to.");
    add_number(type);
    add('.');
    add_number(high);
    add(':');
    add_number(low);
    add('.');
    add_number(flags);
    changed_in(JAPANESE, &value, flags, 8);
    finish();
}

void entry(void) {
    static const WCHAR *const NUMBERS[] = {
        L"1,234.5", L"\\5", L"\xA5" L"5", L"\xFFE5" L"5", L"\xFF04" L"5", L"\xFF3C" L"5", L"$5", L"5\\", L"-\\5", L"\\-5", L"(\\5)", L"\\1,234.5", L"\xFF11\xFF12", L"\xFF0D\xFF15\xFF0E\xFF12", L"\xFF11\xFF0C\xFF12\xFF13\xFF14", L"\xFF08\xFF15\xFF09", L"\x3000" L"5", L"5\x3000", L"\xFF06\xFF28\xFF11\xFF10", L"&H10", L"\xFF11" L"e3", L"1\xFF45" L"3", L"\x4E00", L"5\x5186",
        L"\xFF0B" L"5", L"\xFF0D" L"5", L"-\xFF15", L"\xFF15.5", L"5\xFF0E" L"5", L"1\xFF0C" L"234", L"\x2212" L"5", L"(\xFF15)", L"\xFFE5\xFF15", L"\xFF21", L"\x3001", L"1\x3001" L"2", L"\xFF61" L"5", L"\x2003" L"5", L"\x2009" L"5", L"\x85" L"5", L"\x1680" L"5", L"\xFEFF" L"5", L"\x200B" L"5", L"\x2028" L"5", L"\x202F" L"5", L"\x1C" L"5", L"\x1F" L"5", L"\x180E" L"5",
        L"True", L"False", L"\x771F", L"\x507D", L"\xFF34\xFF52\xFF55\xFF45", L"#TRUE#", L"#FALSE#", L"\x306F\x3044", L"\x3044\x3044\x3048", L"On", L"Off", L"Yes", L"No", L"tRUE", L"fALSE", L"True\x0301",
    };
    static const WCHAR *const DAYS[] = {
        L"1/32", L"32/1", L"0/5", L"5/0", L"2/30", L"30/2", L"Jan 32", L"Jan 0", L"Feb 30", L"1/50",
        L"1/2/2024", L"2024/1/2", L"2024/01/02 3:04:05", L"13/2/2024", L"2/13/2024", L"24/1/2", L"5/6/7", L"13/5/7", L"5/13/7", L"31/5/7", L"5/7/31", L"5/31/7", L"32/1/2", L"1/32/2", L"99/12/31", L"12/31/99", L"31/12/99", L"2/29/4", L"29/2/4", L"4/2/29", L"30/2/5", L"5/2/30", L"0/1/2", L"1/2/0", L"2024/13/5", L"2024/1", L"1/2024", L"100/1/2", L"1/2/100", L"2/3/2024", L"2024/31/1",
        L"2024\x5E74" L"1\x6708" L"2\x65E5", L"2024\x5E74 1\x6708 2\x65E5", L"2024\x5E74" L"1\x6708", L"24\x5E74" L"1\x6708" L"2\x65E5", L"1\x6708" L"2\x65E5 2024\x5E74", L"2024\x5E74" L"13\x6708" L"2\x65E5", L"2024\x5E74" L"1\x6708" L"2\x65E5 3\x6642" L"4\x5206" L"5\x79D2", L"2024\x5E74" L"1\x6708" L"2\x65E5 3:04", L"2024\x5E74" L"1\x6708" L"2\x65E5" L"3:04", L"3\x6642" L"4\x5206" L"5\x79D2", L"3\x6642" L"4\x5206", L"3\x6642", L"2024\x5E74", L"2024\x5E74/1/2", L"2024/1\x6708/2",
        L"\x5348\x524D 3:30", L"\x5348\x5F8C 3:30", L"\x5348\x5F8C" L"3:30", L"3:30 \x5348\x5F8C", L"3:30\x5348\x5F8C", L"\x5348\x5F8C" L"3\x6642" L"30\x5206", L"\x5348\x5F8C 3", L"\x5348\x5F8C 12:30", L"\x5348\x524D 12:30", L"\x5348\x5F8C 13:30", L"3:30 PM", L"PM 3:30", L"3:30 P", L"3PM", L"\x5348 3:30",
        L"2024/1/2(\x706B)", L"2024\x5E74" L"1\x6708" L"2\x65E5(\x706B)", L"2024\x5E74" L"1\x6708" L"2\x65E5 \x706B\x66DC\x65E5", L"\x706B\x66DC\x65E5 2024/1/2",
        L"\x4EE4\x548C" L"6\x5E74" L"1\x6708" L"2\x65E5", L"\x5E73\x6210" L"6\x5E74" L"1\x6708" L"2\x65E5", L"\x662D\x548C" L"6\x5E74" L"1\x6708" L"2\x65E5", L"R6/1/2", L"H6/1/2", L"\x5E73\x6210 6/1/2",
        L"\xFF12\xFF10\xFF12\xFF14/1/2", L"2024\xFF0F" L"1\xFF0F" L"2", L"3\xFF1A" L"30", L"2024/1/2\x3000" L"3:30", L"Jan 5, 2024", L"5 Jan 2024", L"January 5 2024", L"2024 Jan 5", L"24 Jan 5", L"Jan 5 24", L"32 Jan 5", L"5 Jan 32", L"1\x6708 5, 2024", L"1\x6708 5 2024", L"2024 1\x6708 5", L"1 2 2024", L"2024 1 2", L"2024-1-2", L"2024.1.2", L"1,2,2024", L"3.30", L"3.30.10", L"2024/1/2 3", L"2024/1/2 3 PM", L"2024/1/2,3:30", L"2024/1/2, 3:30", L"3:30 2024/1/2",
        L"\x5341\x4E8C\x6708 5 2024", L"\x4E00\x6708 5 2024", L"2024/1/2 \x5348\x5F8C 3:30", L"2024/1/2 \x5348\x5F8C 3\x6642", L"2024\x5E74 1/2", L"1/2 2024\x5E74", L"2024/ 1/ 2", L"24:00", L"23:59:59",
        L"2024\x5E74" L"1\x6708" L"2\x65E5" L"3\x6642" L"4\x5206", L"3\x6642" L"4\x5206 2024/1/2", L"3\x6642 4\x5206", L"3 \x6642", L"3\x6642" L"4", L"3\x6642" L"4:5", L"3:4\x5206", L"4\x5206", L"5\x79D2", L"3\x6642" L"5\x79D2", L"25\x6642", L"3\x6642" L"60\x5206", L"3\x6642 PM", L"3\x6642\x5348\x5F8C", L"2024\x5E74" L"1\x6708" L"2", L"2024\x5E74" L"1", L"2024\x5E74 1 2", L"2024 \x5E74 1 \x6708 2 \x65E5", L"2024\x5E74-1\x6708-2\x65E5", L"2024\x5E74,1\x6708,2\x65E5", L"2\x65E5" L"1\x6708" L"2024\x5E74", L"1\x6708" L"2024\x5E74", L"2024\x5E74" L"2\x65E5", L"2024\x5E74" L"2\x65E5" L"1\x6708", L"2024\x5E74" L"2\x6708" L"30\x65E5", L"99\x5E74" L"1\x6708" L"2\x65E5", L"50\x5E74" L"1\x6708", L"0\x5E74" L"1\x6708" L"2\x65E5", L"100\x5E74" L"1\x6708" L"2\x65E5",
        L"\x4EE4\x548C\x5143\x5E74" L"5\x6708" L"1\x65E5", L"\x4EE4\x548C" L"1\x5E74" L"5\x6708" L"1\x65E5", L"\x4EE4\x548C" L"1\x5E74" L"4\x6708" L"30\x65E5", L"\x4EE4\x548C" L"0\x5E74" L"5\x6708" L"1\x65E5", L"\x4EE4\x548C 6\x5E74 1\x6708 2\x65E5", L"\x4EE4\x548C" L"6/1/2", L"\x4EE4\x548C 6/1/2", L"\x4EE4 6/1/2", L"\x4EE4" L"6/1/2", L"\x5E73" L"6/1/2", L"\x4EE4\x548C" L"100\x5E74" L"1\x6708" L"2\x65E5", L"\x4EE4\x548C" L"2024\x5E74" L"1\x6708" L"2\x65E5", L"\x4EE4\x548C" L"6\x5E74" L"1\x6708", L"\x4EE4\x548C" L"6\x5E74", L"\x4EE4\x548C" L"6/1", L"R6/1", L"R6", L"R 6/1/2", L"R6-1-2", L"R6.1.2", L"R6 1 2", L"R6,1,2", L"r6/1/2", L"h6/1/2", L"S6/1/2", L"T6/1/2", L"M6/1/2", L"A6/1/2", L"P6/1/2", L"R1/2/6", L"R31/12/5", L"R6/1/2 3:30", L"3:30 R6/1/2", L"R6/13/2", L"R6/2/30", L"R6 Jan 2", L"Jan 2 R6", L"1/2/R6", L"1/2 R6",
        L"\x5E73\x6210" L"31\x5E74" L"4\x6708" L"30\x65E5", L"\x5E73\x6210" L"31\x5E74" L"5\x6708" L"1\x65E5", L"\x5E73\x6210" L"35\x5E74" L"1\x6708" L"2\x65E5", L"\x5E73\x6210" L"1\x5E74" L"1\x6708" L"7\x65E5", L"\x5E73\x6210" L"1\x5E74" L"1\x6708" L"8\x65E5", L"\x662D\x548C" L"64\x5E74" L"1\x6708" L"7\x65E5", L"\x662D\x548C" L"64\x5E74" L"1\x6708" L"8\x65E5", L"\x662D\x548C" L"65\x5E74" L"1\x6708" L"8\x65E5", L"\x662D\x548C" L"1\x5E74" L"1\x6708" L"1\x65E5", L"\x5927\x6B63" L"6\x5E74" L"1\x6708" L"2\x65E5", L"\x660E\x6CBB" L"6\x5E74" L"1\x6708" L"2\x65E5", L"\x660E\x6CBB" L"1\x5E74" L"1\x6708" L"2\x65E5", L"\x337E" L"6/1/2", L"\x337B" L"6/1/2", L"\x32FF" L"6/1/2", L"\x897F\x66A6" L"2024/1/2",
        L"2024/1/2 PM 3:30", L"2024/1/2 P 3:30", L"2024/1/2 \x5348\x5F8C 3:30 PM", L"2024/1/2 3:30 \x5348\x5F8C", L"2024/1/2\x5348\x5F8C" L"3:30", L"2024/1/2 \x5348\x5F8C 3", L"\x5348\x5F8C 3:30 2024/1/2", L"\x5348\x5F8C 2024/1/2 3:30", L"1/2/2024 \x5348\x5F8C 3:30", L"2024\x5E74" L"1\x6708" L"2\x65E5\x5348\x5F8C" L"3\x6642", L"2024\x5E74" L"1\x6708" L"2\x65E5 \x5348\x5F8C 3:30", L"2024/1/2 \x5348\x524D 12:30", L"PM 2024/1/2 3:30", L"PM 1/2/2024 3:30",
        L"\xFF13\xFF1A\xFF13\xFF10 \xFF30\xFF2D", L"\xFF2A\xFF41\xFF4E 5 2024", L"\xFF12\xFF10\xFF12\xFF14\x5E74\xFF11\x6708\xFF12\x65E5", L"\xFF32\xFF16/1/2", L"3\xFF0E" L"30",
        L"5 PM 1/2/2024", L"5PM 1/2/2024", L"3:30 PM 1/2/2024", L"3:30PM1/2/2024", L"3:30P1/2/2024", L"3:30 P1/2/2024", L"5 PM Jan 3 2024", L"5 PM 2024\x5E74" L"1\x6708" L"2\x65E5",
        L"R6/1 PM 3:30", L"PM 2024/1 3:30", L"2024/1 PM 3:30", L"2024/1 3:30 PM", L"Jan 2024 PM 3:30", L"\x5348" L"\x5F8C" L" R6/1/2 3:30", L"\x5348" L"\x5F8C" L" \x4EE4" L"\x548C" L"6\x5E74" L"1\x6708" L"2\x65E5" L" 3:30", L"\x5348" L"\x5F8C" L"\x4EE4" L"\x548C" L"6\x5E74" L"1\x6708" L"2\x65E5" L"3:30",
        L"2024\x5E74" L"1\x6708" L" \x5348" L"\x5F8C" L" 3:30", L"R\x5143" L"\x5E74" L"1\x6708" L"2\x65E5", L"PM Jan 5 2024 3:30", L"3:30 PMJan 5 2024", L"3:30\x5348" L"\x5F8C" L"Jan 5 2024", L"3:30 PM\x4EE4" L"\x548C" L"6\x5E74" L"1\x6708" L"2\x65E5", L"P3:30",
        L"P 3:30", L"\x5348" L"3:30", L"2024/1/2P3:30", L"2024/1/2P 3:30", L"2024/1/2 P3:30", L"3:30P", L"3P", L"3 P",
        L"1/2/2024 3P", L"Jan5 2024", L"5Jan 2024", L"2024\x5E74" L"Jan", L"Jan. 2024", L"Jan/5/2024", L"5,Jan,2024", L"2024/1/2 3\x6642" L" PM",
        L"2024/1/2 PM 3\x6642", L"3\x6642" L"PM4\x5206", L"\x5348" L"\x5F8C" L"3\x6642" L" PM", L"1:2:3:4", L"3:", L"65537\x6642", L"65537\x5E74" L"1\x6708" L"2\x65E5", L"65537:2",
        L"4294967297\x6642", L"2024/Jan/5 3:30", L"R 6 1 2", L"R,6/1/2", L"R/6/1/2", L"\x4EE4" L"\x548C" L"/6/1/2", L"\x4EE4" L"\x548C" L" 6 \x5E74" L" 1 \x6708" L" 2 \x65E5", L"R6/1/2/3:30",
        L"2024\x5E74" L" 1\x6708" L" 2\x65E5" L" 3:30", L"3:30:10 2024\x5E74" L"1\x6708" L"2\x65E5", L"2024/1/2 03\x6642" L"04\x5206",
        L"PM3:30", L"A5:30", L"PM5", L"PM 3:30 PM", L"\x5348" L"\x5F8C" L" 3:30 PM", L"PM 5 PM", L"\x5348" L"\x524D" L" 5 PM",
        L"\x5348" L"\x5F8C" L" 5 PM", L"3:30 PM PM", L"PM 1/2/2024 3:30 PM", L"\x5348" L"\x5F8C" L" 2024/1/2 3:30 \x5348" L"\x524D", L"2024/1/2 PM 3", L"2024/1/2 PM 3 PM", L"2024/1/2 PM", L"2024/1/2 \x5348" L"\x5F8C",
        L"\x5348" L"\x5F8C" L" 2024/1/2", L"PM 2024/1/2", L"2024/1/2PM3:30", L"2024/1/2PM 3:30", L"2024/1/2 PM3:30", L"2024/1/2 \x5348" L"\x524D" L" 3:30:10", L"Jan 5 2024 PM 3:30", L"Jan 5 2024 \x5348" L"\x5F8C" L" 3:30",
        L"2024\x5E74" L"1\x6708" L"2\x65E5" L" PM 3:30", L"2024\x5E74" L"1\x6708" L"2\x65E5" L" 3 PM", L"2024\x5E74" L"1\x6708" L"2\x65E5" L" 3:30 PM", L"2024\x5E74" L"1\x6708" L"2\x65E5" L" 3", L"2024/1/2 3\x6642", L"2024/1/2 3\x6642" L"4\x5206", L"2024/1/2 3\x6642" L"4\x5206" L"5\x79D2", L"2024/1/2 \x5348" L"\x5F8C" L"3\x6642",
        L"2024/1/2\x5348" L"\x5F8C" L"3\x6642", L"3\x6642" L"4\x5206" L" 2024\x5E74" L"1\x6708" L"2\x65E5", L"3\x6642" L"4\x5206" L"2024\x5E74" L"1\x6708" L"2\x65E5", L"3:30 2024\x5E74" L"1\x6708" L"2\x65E5", L"3:30 PM 2024\x5E74" L"1\x6708" L"2\x65E5", L"\x5348" L"\x5F8C" L"3:30 2024/1/2", L"3:30\x5348" L"\x5F8C" L"2024/1/2", L"\x5348" L"\x5F8C" L"3\x6642" L"2024/1/2",
        L"3\x6642" L"\x5348" L"\x5F8C" L"2024/1/2", L"4\x5206" L"3\x6642", L"5\x79D2" L"4\x5206" L"3\x6642", L"3\x6642" L"5\x79D2" L"4\x5206", L"3\x6642" L"3\x6642", L"3\x6642" L" 4\x5206" L" 5\x79D2", L"3\x6642" L",4\x5206", L"3\x6642" L":4\x5206",
        L"4\x5206" L"5\x79D2", L"3\x6642" L"4\x5206" L"5", L"3\x6642" L"4\x5206" L"5\x79D2" L"6", L"0\x6642" L"0\x5206", L"24\x6642", L"\x5348" L"\x5F8C" L"3\x6642" L"4\x5206", L"\x5348" L"\x5F8C" L" 3\x6642" L" 4\x5206", L"\x5348" L"\x524D" L"12\x6642",
        L"\x5348" L"\x5F8C" L"12\x6642", L"\x6B63" L"\x5348", L"3\x6642" L"\x534A", L"2024\x5E74" L"1\x6708" L"2\x65E5" L" 3\x6642" L"4\x5206", L"2024\x5E74" L"1\x6708" L"2\x65E5" L",3\x6642" L"4\x5206", L"2024\x5E74" L"1\x6708" L"2\x65E5" L"\x5348" L"\x5F8C" L"3:30", L"2024\x5E74" L"1\x6708" L"2\x65E5" L" \x5348" L"\x5F8C" L" 3", L"2024\x5E74" L"1\x6708" L" 3:30",
        L"2024\x5E74" L"1\x6708" L"3:30", L"2024\x5E74" L" 1\x6708", L"2024\x5E74" L"2024\x5E74" L"1\x6708", L"1\x6708" L"1\x6708" L"2\x65E5", L"2024\x5E74" L"1\x6708" L"2\x65E5" L"3", L"2024 \x5E74" L"1\x6708" L"2\x65E5", L"2024\x5E74" L"01\x6708" L"02\x65E5", L"10000\x5E74" L"1\x6708" L"2\x65E5",
        L"9999\x5E74" L"12\x6708" L"31\x65E5", L"100\x5E74" L"1\x6708", L"\x4EE4" L"\x548C" L"6\x5E74" L"1\x6708" L"2\x65E5" L" 3:30", L"3:30 \x4EE4" L"\x548C" L"6\x5E74" L"1\x6708" L"2\x65E5", L"1\x6708" L"2\x65E5" L" \x4EE4" L"\x548C" L"6\x5E74", L"1\x6708" L"2\x65E5" L"\x4EE4" L"\x548C" L"6\x5E74", L"\x4EE4" L"\x548C", L"\x4EE4" L"\x548C" L" 1/2",
        L"\x4EE4" L"\x548C" L"\x5143" L"\x5E74", L"\x4EE4" L"\x548C" L"\x5143" L"/5/1", L"\x4EE4" L"\x548C" L" \x5143" L"\x5E74" L"5\x6708" L"1\x65E5", L"\x5E73" L"\x6210" L"\x5143" L"\x5E74" L"1\x6708" L"8\x65E5", L"\x662D" L"\x548C" L"\x5143" L"\x5E74" L"12\x6708" L"25\x65E5", L"R\x5143" L"/5/1", L"\x662D" L"6/1/2", L"\x5927" L"6/1/2",
        L"\x660E" L"6/1/2", L"\x6176" L"\x5FDC" L"3\x5E74" L"1\x6708" L"2\x65E5", L"\x4EE4" L"\x548C" L"6\x5E74" L"1\x6708" L"2\x65E5" L"\x5348" L"\x5F8C" L"3\x6642", L"R06/01/02", L"R6\x5E74" L"1\x6708" L"2\x65E5", L"R 6\x5E74" L"1\x6708" L"2\x65E5", L"r6\x5E74" L"1\x6708", L"R.6.1.2",
        L"R6/1/2 PM 3:30", L"PM R6/1/2 3:30", L"R6/1/2 3 PM", L"R6 1\x6708" L"2\x65E5", L"R6 5 Jan", L"R6 Jan", L"R6/2", L"\x4EE4" L"\x548C" L"6\x5E74" L"2\x65E5" L"1\x6708",
        L"\x4EE4" L"\x548C" L"6\x5E74" L"1\x6708" L"2", L"R0/1/2", L"R7982/1/2", L"R7981/12/31", L"R1/1/1", L"R6/1/2/3", L"RR6/1/2", L"\x4EE4" L"\x548C" L"\x548C" L"6/1/2",
        L"RE6/1/2", L"2024/1/2 R", L"R3:30", L"\x4EE4" L"\x548C" L"3:30", L"\x5143" L"\x5E74" L"1\x6708" L"2\x65E5", L"2024\x5E74" L"1\x6708" L"2\x65E5" L" Jan", L"Jan 2024\x5E74", L"Jan 5\x65E5" L" 2024\x5E74",
        L"1/2/2024\x5E74", L"\xFF2A" L"\xFF21" L"\xFF2E" L" 5 2024", L"\xFF15" L"\x3000" L"\xFF2A" L"\xFF41" L"\xFF4E" L"\x3000" L"\xFF12" L"\xFF10" L"\xFF12" L"\xFF14", L"\xFF2A" L"\xFF41" L"\xFF4E" L"\xFF0E" L" 5 2024", L"2024\xFF0D" L"1\xFF0D" L"2", L"2024\xFF0C" L"1\xFF0C" L"2", L"\xFF12" L"\xFF10" L"\xFF12" L"\xFF14" L"\xFF0E" L"\xFF11", L"\x6708" L" 1/2/2024",
        L"2024/1/2 (\x706B" L")", L"2024/1/2 Tue", L"AD 2024/1/2", L"2024/1/2 3\xFF1A" L"30\xFF1A" L"10", L"24/2/30", L"30/2/24", L"2/30/24", L"30/24/2",
        L"12/13/14", L"13/14/12", L"14/13/12", L"10/11/12", L"10/11/99", L"99/10/11", L"11/99/10", L"0/2/29",
        L"29/2/0", L"2/29/0", L"Jan 30 2", L"Feb 30 24", L"Feb 29 23", L"Jan 0 5", L"Jan 5 0", L"5 Jan 24", L"5 24 Jan", L"24 5 Jan", L"Jan 2024", L"4/29/2", L"4/31/2", L"2/28/29", L"2/29/28", L"0/0/1", L"0/12/0", L"12/0/1", L"30/4/31", L"31/4/30", L"1/31/31",
    };
    static const WCHAR *const YEARLESS[] = {
        L"2 PM 3", L"1 PM 2", L"1/2 3PM", L"1/2 3:30 PM", L"PM 1/2 3 PM", L"PM 1/2 3:30 PM",
        L"1\x6708" L"2\x65E5" L" 3 PM", L"3 PM 1\x6708" L"2\x65E5", L"1/2 \x5348" L"\x5F8C" L"3\x6642", L"Jan 5 3\x6642", L"Jan 5 3:30 PM", L"1,2 PM 3:30", L"3 PM Jan 5",
        L"1/2", L"13/2", L"2/13",
        L"1/31", L"31/1", L"13/13", L"1 2", L"1,2", L"1-2",
        L"1/2 3:30", L"3:30 1/2", L"1/2 3 PM", L"PM 1/2 3:30", L"PM 1/2", L"1/2 PM 3:30", L"PM 3:30 1/2", L"Jan 5",
        L"5 Jan", L"PM 5 Jan 3:30", L"PM Jan 5 3:30", L"5 Jan PM 3:30", L"1\x6708" L"2\x65E5",
        L"1\x6708" L" 2\x65E5", L"2\x65E5" L"1\x6708", L"1\x6708", L"2\x65E5", L"1\x6708" L"2\x65E5" L"3:30", L"1\x6708" L"2\x65E5" L" 3\x6642", L"1\x6708" L"2\x65E5" L"3\x6642" L"4\x5206", L"1\x6708" L"2",
        L"1\x6708" L"/2\x65E5", L"3\x6642" L" 1\x6708" L"2\x65E5", L"3:30 1\x6708" L"2\x65E5", L"\x5348" L"\x5F8C" L"3:30 1\x6708" L"2\x65E5", L"\x5348" L"\x5F8C" L" 1/2 3:30", L"\x5348" L"\x5F8C" L"1/2 3:30", L"\x5348" L"\x5F8C" L" 1\x6708" L"2\x65E5" L" 3:30", L"1\x6708" L"2\x65E5" L" \x5348" L"\x5F8C" L"3:30",
        L"1/2 \x5348" L"\x5F8C" L" 3:30", L"2\x6708" L"30\x65E5", L"1/2 3\x6642", L"\xFF11" L"\xFF0F" L"\xFF12", L"\xFF11" L"\x6708" L"\xFF12" L"\x65E5",
    };
    static const DWORD VALUES[][3] = {
        {5, 0x40934A00, 0}, {5, 0xBF1A36E2, 0xEB1C432D}, {6, 0, 12345}, {6, 0xFFFFFFFF, 0xFFFFCFC7}, {11, 0, 0xFFFF}, {11, 0, 0}, {7, 0x40E62008, 0}, {7, 0x40E62018, 0}, {7, 0x40E62000, 0}, {7, 0x3FE00000, 0}, {7, 0x3FD00000, 0}, {7, 0, 0}, {7, 0xC1241034, 0}, {7, 0x41469240, 0x80000000}, {7, 0x40E1D5C0, 0}, {7, 0x40D4F040, 0}, {7, 0xBFF40000, 0},
    };
    static const unsigned short FLAGS[] = {0, 2, 0x10, 0x12, 4, 0x20, 0x40};
    DWORD i;
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("varjapan: start\r\n");
    for (i = 0; i < sizeof NUMBERS / sizeof NUMBERS[0]; i++) {
        number(NUMBERS[i]);
    }
    for (i = 0; i < sizeof DAYS / sizeof DAYS[0]; i++) {
        day(DAYS[i]);
    }
    for (i = 0; i < sizeof YEARLESS / sizeof YEARLESS[0]; i++) {
        yearless(YEARLESS[i], 0);
    }
    yearless(L"3 PM 1/2", 1);
    yearless(L"3PM 1/2", 1);
    for (i = 0; i < sizeof VALUES / sizeof VALUES[0]; i++) {
        for (k = 0; k < sizeof FLAGS / sizeof FLAGS[0]; k++) {
            to_text(VALUES[i][0], VALUES[i][1], VALUES[i][2], FLAGS[k]);
        }
    }
    put("varjapan: end\r\n");
    ExitProcess(42);
}
