#include "out.h"

/* msvcrt の文字列をその場で書き換える関数と _s の形、照合、字の判定、64 ビットの回転、_wtof、_lfind_s。 */

int _fltused = 0;
typedef unsigned short W;
typedef __SIZE_TYPE__ N;
#define F(type, name, ...) IMPORT type __cdecl name(__VA_ARGS__);
F(int *, _errno, void)
F(char *, _strrev, char *) F(W *, _wcsrev, W *) F(char *, _strset, char *, int) F(W *, _wcsset, W *, W)
F(char *, _strnset, char *, int, N) F(W *, _wcsnset, W *, W, N)
F(int, _strlwr_s, char *, N) F(int, _strupr_s, char *, N) F(int, _wcslwr_s, W *, N) F(int, _wcsupr_s, W *, N)
F(int, _strset_s, char *, N, int) F(int, _wcsset_s, W *, N, W) F(int, _strnset_s, char *, N, int, N) F(int, _wcsnset_s, W *, N, W, N)
F(int, _stricoll, const char *, const char *) F(int, _wcsicoll, const W *, const W *)
F(int, _strncoll, const char *, const char *, N) F(int, _wcsncoll, const W *, const W *, N)
F(int, _strnicoll, const char *, const char *, N) F(int, _wcsnicoll, const W *, const W *, N)
F(unsigned long long, _rotl64, unsigned long long, int) F(unsigned long long, _rotr64, unsigned long long, int)
F(long long, _abs64, long long) F(int, __toascii, int) F(int, __iscsym, int) F(int, __iscsymf, int) F(int, iswascii, W)
F(double, _wtof, const W *)
typedef int(__cdecl *Told)(void *, const void *, const void *);
F(void *, _lfind_s, const void *, const void *, unsigned int *, N, Told, void *)
F(void *, _lsearch_s, const void *, void *, unsigned int *, N, Told, void *)

#define ROOM 8

static char narrow[ROOM + 1];
static W wide[ROOM + 1];

static void fill(const char *from) {
    int i;
    for (i = 0; i < ROOM; i++) {
        narrow[i] = '.';
        wide[i] = '.';
    }
    for (i = 0; from[i] != 0; i++) {
        narrow[i] = from[i];
        wide[i] = (W)(unsigned char)from[i];
    }
    narrow[i] = 0;
    wide[i] = 0;
    narrow[ROOM] = 0;
}

/* 器の中身を、0 は '0'、その他の ASCII でない単位は '?' にして書き、errno を書く。 */
static void shown(const char *name, int is_wide) {
    char text[ROOM + 1];
    int i;
    for (i = 0; i < ROOM; i++) {
        unsigned int unit = is_wide ? wide[i] : (unsigned char)narrow[i];
        text[i] = unit == 0 ? '0' : unit < 0x7F ? (char)unit : '?';
    }
    text[ROOM] = 0;
    put(name);
    put(" [");
    put(text);
    put("]\r\n");
    line("  errno", (DWORD)*_errno());
    *_errno() = 0;
}

static int __cdecl differ(void *context, const void *a, const void *b) {
    return (*(const int *)a - *(const int *)b) * *(int *)context;
}

void entry(void) {
    static const char *const texts[] = {"", "aB1_z", "ABCDEFG", "abcdefgh"};
    static const N sizes[] = {0, 1, 5, 6, 8};
    int t;
    int s;
    N count;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    *_errno() = 0;
    for (t = 0; t < 3; t++) {
        fill(texts[t]);
        _strrev(narrow);
        shown("rev", 0);
        _wcsrev(wide);
        shown("wrev", 1);
        fill(texts[t]);
        _strset(narrow, '#');
        shown("set", 0);
        _wcsset(wide, 0x100);
        shown("wset", 1);
        for (count = 0; count < 9; count += 4) {
            fill(texts[t]);
            _strnset(narrow, '#', count);
            shown("nset", 0);
            _wcsnset(wide, '#', count);
            shown("wnset", 1);
        }
    }
    for (t = 0; t < 3; t++) {
        for (s = 0; s < 5; s++) {
            line("size", (DWORD)sizes[s]);
            fill(texts[t]);
            line("lwr_s", (DWORD)_strlwr_s(narrow, sizes[s]));
            shown("", 0);
            line("wlwr_s", (DWORD)_wcslwr_s(wide, sizes[s]));
            shown("", 1);
            fill(texts[t]);
            line("upr_s", (DWORD)_strupr_s(narrow, sizes[s]));
            shown("", 0);
            line("wupr_s", (DWORD)_wcsupr_s(wide, sizes[s]));
            shown("", 1);
            fill(texts[t]);
            line("set_s", (DWORD)_strset_s(narrow, sizes[s], '#'));
            shown("", 0);
            line("wset_s", (DWORD)_wcsset_s(wide, sizes[s], '#'));
            shown("", 1);
            for (count = 0; count < 9; count += 4) {
                fill(texts[t]);
                line("nset_s", (DWORD)_strnset_s(narrow, sizes[s], '#', count));
                shown("", 0);
                line("wnset_s", (DWORD)_wcsnset_s(wide, sizes[s], '#', count));
                shown("", 1);
            }
        }
    }
    line("null lwr", (DWORD)_strlwr_s(0, 4));
    line("null set", (DWORD)_strset_s(0, 4, 'a'));
    line("null nset", (DWORD)_strnset_s(0, 0, 'a', 0));
    line("null nset size", (DWORD)_wcsnset_s(0, 4, 'a', 0));
    line("errno", (DWORD)*_errno());
    *_errno() = 0;
    {
        static const char *const pairs[][2] = {{"", ""}, {"a", "A"}, {"a", "c"}, {"c", "a"}, {"abc", "abd"}, {"ab", "abcd"}, {"Z", "a"}};
        int p;
        for (p = 0; p < 7; p++) {
            W a[8];
            W b[8];
            int i;
            for (i = 0; i < 8; i++) {
                a[i] = b[i] = 0;
            }
            for (i = 0; pairs[p][0][i] != 0; i++) {
                a[i] = (W)pairs[p][0][i];
            }
            for (i = 0; pairs[p][1][i] != 0; i++) {
                b[i] = (W)pairs[p][1][i];
            }
            line("icoll", (DWORD)_stricoll(pairs[p][0], pairs[p][1]));
            line("wicoll", (DWORD)_wcsicoll(a, b));
            for (count = 0; count < 4; count += 3) {
                line("ncoll", (DWORD)_strncoll(pairs[p][0], pairs[p][1], count));
                line("wncoll", (DWORD)_wcsncoll(a, b, count));
                line("nicoll", (DWORD)_strnicoll(pairs[p][0], pairs[p][1], count));
                line("wnicoll", (DWORD)_wcsnicoll(a, b, count));
            }
        }
        line("null icoll", (DWORD)_stricoll(0, "a"));
        line("null ncoll", (DWORD)_strncoll("a", 0, 2));
        line("long ncoll", (DWORD)_strncoll("a", "b", 0x80000000u));
        line("errno", (DWORD)*_errno());
    }
    for (t = -1; t < 260; t += 13) {
        line("toascii", (DWORD)__toascii(t));
        line("  csym", __iscsym(t) != 0);
        line("  csymf", __iscsymf(t) != 0);
        line("  wascii", iswascii((W)t) != 0);
    }
    line("csym _", __iscsym('_') != 0);
    for (t = -1; t <= 65; t += 11) {
        unsigned long long left = _rotl64(0x0123456789ABCDEFull, t);
        unsigned long long right = _rotr64(0x0123456789ABCDEFull, t);
        line("rotl64", (DWORD)(left >> 32));
        line("  low", (DWORD)left);
        line("rotr64", (DWORD)(right >> 32));
        line("  low", (DWORD)right);
    }
    line("abs64", (DWORD)(_abs64(-0x100000002ll) >> 32));
    line("  low", (DWORD)_abs64(-0x100000002ll));
    {
        static const W numbers[][12] = {{' ', '\t', '1', '.', '5', 'e', '2', 'x', 0}, {0x3000, '-', '2', 0}, {'3', 0xFF11, 0}, {'+', '.', '2', '5', 0}, {0}};
        for (t = 0; t < 5; t++) {
            union {
                double value;
                unsigned long long bits;
            } u;
            u.value = _wtof(numbers[t]);
            line("wtof", (DWORD)(u.bits >> 32));
            line("  low", (DWORD)u.bits);
        }
    }
    {
        int values[8] = {5, 3, 9, 1};
        unsigned int used = 4;
        int direction = 1;
        int key = 9;
        line("lfind_s", (DWORD)((int *)_lfind_s(&key, values, &used, sizeof(int), differ, &direction) - values));
        key = 7;
        line("  none", _lfind_s(&key, values, &used, sizeof(int), differ, &direction) == 0);
        line("  added", (DWORD)((int *)_lsearch_s(&key, values, &used, sizeof(int), differ, &direction) - values));
        line("  used", used);
        *_errno() = 0;
        line("  bad", _lfind_s(&key, values, &used, 0, differ, &direction) == 0);
        line("errno", (DWORD)*_errno());
    }
    ExitProcess(42);
}
