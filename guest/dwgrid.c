/* 探り: 区切りと部分の組ごとの、数字の置き換え (方法 0) と NLS の関数の答え。 */
#include "dwrite.h"
IMPORT void *WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(void *module, const char *name);
typedef HRESULT(WINAPI *SUBSTITUTE)(void *self, DWORD method, const WCHAR *locale, DWORD ignore, void **got);
typedef DWORD(WINAPI *VALID)(const WCHAR *name);
typedef DWORD(WINAPI *INFO)(const WCHAR *name, DWORD type, WCHAR *data, DWORD size);
static void *factory;
static VALID valid;
static INFO info;
static WCHAR name[200];
static char row[200];
static DWORD filled;
static void flush(void) {
    row[filled] = 0;
    if (filled) { put(row); put("\r\n"); }
    filled = 0;
}
static DWORD append(DWORD at, const char *text) {
    while (*text) { name[at++] = (unsigned char)*text++; }
    name[at] = 0;
    return at;
}
static void check(void) {
    void *got;
    WCHAR data[100];
    DWORD bits = 0;
    DWORD e;
    SetLastError(MARK);
    if (SLOT(factory, 22, SUBSTITUTE)(factory, 0, name, 0, &got) == 0) { bits |= 1; release(got); }
    if (GetLastError() != MARK) bits |= 2;
    SetLastError(MARK);
    if (valid(name)) bits |= 4;
    if (GetLastError() != MARK) bits |= 8;
    SetLastError(MARK);
    if (info(name, 0x5c, data, 100)) bits |= 16;
    e = GetLastError();
    if (e != MARK) bits |= 32;
    row[filled++] = "0123456789abcdef"[bits >> 4];
    row[filled++] = "0123456789abcdef"[bits & 15];
    if (filled == 128) flush();
}
static const char *const FIRST[] = {"a", "x", "aa", "aaa", "aaaa", "en"};
static const char *const PART[] = {"b", "bb", "bbb", "bbbb", "bbbbb", "bbbbbbbb", "bbbbbbbbb", "1", "11", "111", "1111", "11111", "1bbb", "b1", "bb1", "b111", "x"};
static const char *const SMALL[] = {"b", "bb", "bbb", "bbbb", "bbbbb", "111", "1bbb", "x"};
static const char SEP[2][2] = {"-", "_"};
void entry(void) {
    DWORD a, b, c, d, s, t, u, n, m, k;
    void *kernel = LoadLibraryA("kernel32.dll");
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    valid = (VALID)GetProcAddress(kernel, "IsValidLocaleName");
    info = (INFO)GetProcAddress(kernel, "GetLocaleInfoEx");
    DWriteCreateFactory(1, &IID_FACTORY, &factory);
    put("one\r\n");
    for (a = 0; a < COUNT(FIRST); a++) { append(0, FIRST[a]); check(); }
    flush(); put("two\r\n");
    for (a = 0; a < COUNT(FIRST); a++) for (s = 0; s < 2; s++) for (b = 0; b < COUNT(PART); b++) {
        append(append(append(0, FIRST[a]), SEP[s]), PART[b]); check(); }
    flush(); put("three\r\n");
    for (a = 0; a < COUNT(FIRST); a++) for (s = 0; s < 2; s++) for (b = 0; b < COUNT(PART); b++) for (t = 0; t < 2; t++) for (c = 0; c < COUNT(PART); c++) {
        n = append(append(append(0, FIRST[a]), SEP[s]), PART[b]);
        append(append(n, SEP[t]), PART[c]); check(); }
    flush(); put("four\r\n");
    for (a = 1; a < 3; a++) for (s = 0; s < 2; s++) for (b = 0; b < COUNT(SMALL); b++) for (t = 0; t < 2; t++) for (c = 0; c < COUNT(SMALL); c++) for (u = 0; u < 2; u++) for (d = 0; d < COUNT(SMALL); d++) {
        n = append(append(append(0, FIRST[a]), SEP[s]), SMALL[b]);
        m = append(append(n, SEP[t]), SMALL[c]);
        k = append(append(m, SEP[u]), SMALL[d]); (void)k; check(); }
    flush(); put("length\r\n");
    for (a = 1; a <= 180; a++) { for (n = 0; n < a; n++) name[n] = n == 2 ? '-' : 'a'; name[a] = 0; check(); }
    flush(); put("length underscore\r\n");
    for (a = 1; a <= 180; a++) { for (n = 0; n < a; n++) name[n] = n % 3 == 1 ? (n == 1 ? '_' : '_') : 'x'; name[a] = 0; check(); }
    flush();
    ExitProcess(42);
}
