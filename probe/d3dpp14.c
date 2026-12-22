/* 長い名前と長い文の境目と、defined という名前のマクロ。 */
#include "d3dppbody.h"
static char words[600000];
static DWORD put_in(DWORD at, const char *what) { while (*what != 0) words[at++] = *what++; return at; }
static const char *const FORMS[] = {"#X", "#undef A X", "#undef X X", "#pragma X", "#include \"X\"", "#define A(X,X)", "#define X(x) x\nX()", "#define X 1\n#define X 2", "#error X", "#line 7 \"X\"\nb", "#line 7 \"X\"\n#bogus", "#pragma message(\"X\")", "X", "#define S(x) #x\nS(X)", "#if X X\n#endif", "#pragma ruledisable \"X\"\nb"};
static char longname[600000];
static void go(const char *form, DWORD size, const char *name, void **code, void **errors, DWORD *result) {
    DWORD at = 0, i, k;
    for (i = 0; form[i] != 0; i++) { if (form[i] == 'X') { for (k = 0; k < size; k++) words[at++] = 'x'; } else words[at++] = form[i]; }
    words[at] = 0; *code = *errors = NULL; opens = 6;
    *result = D3DPreprocess(words, at, name, NULL, &handler, code, errors);
}
static DWORD span_of(void *blob) { return blob == NULL ? 0 : CALL0(blob, 4); }
/* 答えの種類: 結果と、誤りの文が決まった文だけか。 */
static DWORD kind(DWORD result, void *errors) {
    const char *t; DWORD k = result * 4;
    if (errors != NULL) { t = (const char *)CALL0(errors, 3); if (t[0] == 'E' && t[1] == 'r') k += 1; else if (t[0] == 'U' && t[1] == 'n') k += 2; }
    return k;
}
static void part(const char *what, void *blob) {
    const char *t; DWORD size, i; char c[2] = {0, 0};
    say(what); size = span_of(blob); hex(size); if (blob == NULL) return;
    t = (const char *)CALL0(blob, 3); say(" |");
    for (i = 0; i < size; i++) { if (i == 60 && size > 110) { say("..."); i = size - 40; } if (t[i] == '\n') say("\\n"); else if (t[i] == 0) say("\\0"); else { c[0] = t[i]; say(c); } }
    say("|");
}
static void reveal(const char *form, DWORD size, const char *name) {
    void *code, *errors; DWORD result;
    go(form, size, name, &code, &errors, &result);
    say("    "); hex(size); say(" ->"); hex(result); part(" code", code); part(" errors", errors); say("\r\n"); flush();
}
void entry(void) {
    static const DWORD SIZES[] = {200, 237, 238, 247, 248, 249, 254, 255, 256, 257, 300, 511, 512, 1023, 1024, 2000, 4000, 8000, 20000, 60000};
    DWORD f, n, i; void *code, *errors; DWORD result, first, low, high, middle; const char *names[3];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    names[0] = ""; names[1] = "n"; names[2] = "0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789";
    for (f = 0; f < sizeof FORMS / sizeof FORMS[0]; f++) for (n = 0; n < 3; n++) {
        say(FORMS[f]); hex(n); say("\r\n"); flush();
        if (n == 0) for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) reveal(FORMS[f], SIZES[i], names[n]);
        go(FORMS[f], 10, names[n], &code, &errors, &result); first = kind(result, errors);
        low = 10; high = 70000;
        go(FORMS[f], high, names[n], &code, &errors, &result);
        if (kind(result, errors) == first) { say("    same\r\n"); continue; }
        while (high - low > 1) { middle = low + (high - low) / 2; go(FORMS[f], middle, names[n], &code, &errors, &result); if (kind(result, errors) == first) low = middle; else high = middle; }
        reveal(FORMS[f], low, names[n]); reveal(FORMS[f], high, names[n]);
    }
    say("long names\r\n");
    for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
        for (n = 0; n < SIZES[i]; n++) longname[n] = 'y';
        longname[n] = 0;
        reveal("#bogus\nb __FILE__", 1, longname);
        longname[0] = 'C'; longname[1] = ':'; longname[2] = '\\';
        reveal("#bogus\nb __FILE__", 1, longname);
    }
    { static const char *const SRC[] = {"#if defined(A)\nq\n#else\nr\n#endif", "#if defined A\nq\n#else\nr\n#endif", "#if defined\nq\n#else\nr\n#endif", "#if defined(Z)\nq\n#else\nr\n#endif", "#if !defined(A)\nq\n#else\nr\n#endif", "#if defined + 1\nq\n#else\nr\n#endif", "#ifdef defined\nq\n#endif", "defined defined(A)", "#if defined == 2\nq\n#else\nr\n#endif", "#if defined(A) == 2\nq\n#else\nr\n#endif", "#if (defined)\nq\n#else\nr\n#endif", "#if 1 defined\nq\n#endif", "#if A\nq\n#else\nr\n#endif"};
      static const char *const WITH[][6] = {{"defined", "2", NULL}, {"defined", "", NULL}, {"defined", "2", "A", "1", NULL}, {"A", "1", "defined", "2", NULL}, {"defined", "A", "A", "1", NULL}, {"A", "defined", NULL}, {"A", "defined(A)", NULL}, {"defined", "2", "A", "A", NULL}};
      for (i = 0; i < sizeof WITH / sizeof WITH[0]; i++) for (n = 0; n < sizeof SRC / sizeof SRC[0]; n++) {
        hex(i); hex(n); flush(); code = errors = NULL;
        for (f = 0; SRC[n][f] != 0; f++) {}
        result = D3DPreprocess(SRC[n], f, "n", WITH[i], NULL, &code, &errors); say(" ->"); hex(result); show_text(" code", code); show_text(" errors", errors); say("\r\n"); flush();
      } }
    ExitProcess(42);
}
