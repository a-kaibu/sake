/*
 * RichEdit20A の行の分け方と、縦の棒と、リンクの描き方の縦断シナリオ (体験版 c02c の Inno Setup の読むだけの欄)。隠れた欄に一つの段落を
 * 流し込んで、行の数 (EM_GETLINECOUNT) と二行目の頭 (EM_LINEINDEX) を書く。行の幅は、幅の違う字を前に置いて測る。次に、行の数を替えて棒の
 * 範囲を書き、最後に、リンクを含む文書の欄と、行の数の違う細い欄を見せて、画素を書く。資源は guest/wizlines.rc。
 */
#define SCENARIO "wizlines"
#define WIZARD_PARTS_ONLY
#define WATCHED 24
#define PAGE 23
#define SHOWN 3
#include "wizpaint.h"
#include "lastkey.h"
#define state rich_state
#include "richtext.h"
#undef state

typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int pos;
    int track;
} BAR;

/* 前に置く字と、漢字の数と、後に置く字。 */
typedef struct {
    const char *before;
    int count;
    const char *after;
} PARAGRAPH;

IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI GetScrollInfo(HWND hwnd, int bar, BAR *info);
#define EM_GETLINECOUNT 0x00BAu
#define EM_LINEINDEX 0x00BBu
#define NARROW 5
#define MIXED 12
#define RELOADS 7

static const PARAGRAPH PARAGRAPHS[] = {
    {"", 45, ""},
    {"i", 45, ""},
    {"1", 45, ""},
    {"m", 45, ""},
    {"1i", 45, ""},
    {"ii", 45, ""},
    {"mi", 45, ""},
    {"11", 45, ""},
    {"iii", 45, ""},
    {"m1", 45, ""},
    {"1m", 45, ""},
    {"mm", 45, ""},
    {"A", 45, ""},
    {"Ai", 45, ""},
    {"\x82\xa0", 45, ""},
    {"\x82\xa2", 45, ""},
    {"", 40, "\x81""A\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81""B\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81v\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81j\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81[\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x83""b\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x82\xe5\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x83@\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81""E\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81`\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81I\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81H\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81J\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81X\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81""c\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81""F\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81G\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81\x93\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81""C\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81""D\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81\xa6\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\xa1\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\xa3\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\xb0\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\xaf\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\xb6\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, ")\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "!\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, ",\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, ".\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "?\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "%\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, ":\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "a\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "1\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "/\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81u\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81i\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81w\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81y\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81m\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81\x8f\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "(\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "$\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "[\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\xa5\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 36, "abc def \x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 37, " \x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 38, " \x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 38, "  \x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 38, "\x81@\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 37, "\x81@\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 36, "ab\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 37, "abcdef\x8a\xbf"},
    {"", 38, "abc def"},
    {"", 38, "\x81""A\x81""B\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 38, "\x81v\x81""B\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 36, "\x81u\x81u\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 37, "\x81u\x81v\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 37, "a,\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 36, "C++ \x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 36, "(C) 2009 \x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 35, "DirectX \x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 37, "1,234\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 37, "a-b-c-d\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 36, "a/b/c/d/e/f"},
    {"The quick brown fox jumps over the lazy dog, and then 1994-2007 the (parenthesised) foundation at http://www.example.org/abc/ ", 0, "goes on."},
    {"Copyright(C)2009 AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", 0, ""},
    {"", 30, "http://www.example.org/abc/def\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, " \x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, " \x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "  \x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81@\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81@\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 38, "ab\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "abcdef\x8a\xbf"},
    {"", 40, "\x81""A\x81""B\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81""A\x81""B\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81v\x81""B\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81u\x81u\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 38, "\x81u\x81u\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81u\x81v\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a,\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "(C) \x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "(C)\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 38, "DirectX \x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "1,234\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a-b-c-d\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81w\x81u\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81v\x81""A\x81""B\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 38, "\x81u\x81""A\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "ab\x81""A\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a\x8a\xbf\x81""B\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x8a\xbf\x81[\x81""A\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 35, "abc\x81idef\x81j\x81""A\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81x\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81z\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81n\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81l\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81r\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81t\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81p\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81T\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81R\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x83\x96\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x83\x95\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x82\xec\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x83\x8e\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\xde\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\xdf\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\xac\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\xa4\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\xa5\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "]\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "}\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, ";\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "-\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "+\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "&\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\"\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "'\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81h\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81""f\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81\\\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81@\x81""B\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81""d\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81\x8b\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x81\x8e\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x82\x9f\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x82`\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "\x82P\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "=\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "_\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "~\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "#\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "@\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, "*\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81k\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81q\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81s\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81o\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\xa2\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "{\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\"\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "'\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "&\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "+\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81g\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81""e\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "#\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "@\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81\x90\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81\x94\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81\x97\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "&\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "=\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "<\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, ">\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "*\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a(b\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a\x81u\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, " )\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, " )\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 40, " \x81""B\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81""Babc\x8a\xbf"},
    {"", 39, ")abc\x8a\xbf"},
    {"", 39, ")\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\x81""B\x81u\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\xb6\xb6\xb6\xb6\x8a\xbf"},
    {"", 39, "a\xb6\xb6\x8a\xbf"},
    {"", 39, "\xb6\x82\x81""a\x8a\xbf"},
    {"", 39, "\xb6""ab\x8a\xbf"},
    {"", 39, "\x82\x81\x82\x82\x8a\xbf"},
    {"", 39, "\x81uab\x8a\xbf"},
    {"", 39, "\x81u \x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "$12\x8a\xbf"},
    {"", 39, "-1\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a-\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a.\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a. \x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a/\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a:\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a!b\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a?b\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a%b\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a;b\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a+b\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a&b\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a_b\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a=b\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a((\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a))\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "a--\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "))\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 39, "\t\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"},
    {"", 38, "\t\x8a\xbf\x8a\xbf\x8a\xbf\x8a\xbf"}};

/* 932 の文書。リンクと、半角のカナと、記号と、タブを含む。 */
static const char DOCUMENT[] =
    "\x81u\x8c\xa9\x96{\x81v\x82\xcd http://www.example.org/ \x82\xf0\x8c\xa9\x82\xc4\x82\xad\x82\xbe\x82\xb3\x82\xa2\x81""B\r\n"
    "\x8c\xa9\x96{ (www.example.com)\x81""Amailto:sake@example.org\x81""B\r\n"
    "ftp://ftp.example.net/a_b?c=1 end https://example.org/\x8a\xbf\x8e\x9a\x82\xc5\x82\xb7\x81""B\r\n"
    "by the Example.org Foundation, http://www.example.org/\r\n"
    "\xca\xdd\xb6\xb8 \xb6\xc5\x81""A\x81i\x83J\x83""b\x83R\x81j\x81w\x93\xf1\x8f""d\x81x\x81y\x8ap\x81z\x81""c\x81\x93\x81\x95\x81\x94\x81\x97 \x87@\x87W\x81\x8e\x81\xf4\r\n"
    "tab\there\r\n"
    "The quick brown fox jumps over the lazy dog, and then the (parenthesised) foundation goes on.";

static char text[1024];

static DWORD CALLBACK give(DWORD cookie, unsigned char *buffer, LONG size, LONG *count) {
    const char **at = (const char **)cookie;
    LONG i;
    for (i = 0; i < size && **at != 0; i++) {
        buffer[i] = (unsigned char)*(*at)++;
    }
    *count = i;
    return 0;
}

static void load(HWND hwnd, const char *content) {
    EDITSTREAM how;
    how.cookie = (DWORD)&content;
    how.error = 0;
    how.callback = give;
    SendMessageA(hwnd, EM_STREAMIN, SF_TEXT, (LPARAM)&how);
}

static int append(int at, const char *more) {
    while (*more != 0) {
        text[at++] = *more++;
    }
    text[at] = 0;
    return at;
}

static const char *lines(int count) {
    int at = append(0, "1");
    int i;
    for (i = 1; i < count; i++) {
        at = append(at, "\r\n2");
    }
    return text;
}

static HWND field(int slot, const char *name, int x, int y, int cx, int cy, HWND parent) {
    HWND made = window(name, slot, "SakeViewer", 0x200, WS_VIEWER, "", x, y, cx, cy, parent);
    SendMessageA(made, WM_SETTEXT, 0, 0);
    SendMessageA(made, WM_SETFONT, (WPARAM)small, 1);
    SendMessageA(made, EM_LIMITTEXT, 0, 0);
    SendMessageA(made, EM_SETMODIFY, 0, 0);
    SendMessageA(made, EM_SETBKGNDCOLOR, 0, 0xFFFFFF);
    SendMessageA(made, EM_SETEVENTMASK, 0, ENM_LINK);
    SendMessageA(made, EM_AUTOURLDETECT, 1, 0);
    SendMessageA(made, EM_EXLIMITTEXT, 0, 0x7FFFFFFE);
    return made;
}

static void bar(HWND hwnd) {
    BAR info = {28, 23, 0x55, 0x55, 0x55, 0x55, 0x55};
    RECT rect;
    put_value(" got", (DWORD)GetScrollInfo(hwnd, 1, &info));
    put_value(" min", (DWORD)info.min);
    put_value(" max", (DWORD)info.max);
    put_value(" page", info.page);
    put_value(" pos", (DWORD)info.pos);
    put_value(" track", (DWORD)info.track);
    GetClientRect(hwnd, &rect);
    put_rect(" client", &rect);
    put("\r\n");
}

void entry(void) {
    static const int counts[NARROW] = {5, 7, 8, 9, 40};
    static const char *const mixes[MIXED] = {
        "a\r\nb\r\nc\r\n\x8a\xbf\r\nd\r\ne\r\nf\r\ng\r\nh",
        "\x8a\xbf\r\na\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh",
        "a\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh\r\n\x8a\xbf",
        "a\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh\r\n\x8a\xbf\r\n",
        "\x8a\xbf\r\n\r\n\r\n\r\n\r\n\r\n\r\n\r\n",
        "\r\n\r\n\r\n\r\n\r\n\r\n\r\n\r\n\x8a\xbf",
        "a\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh\r\n",
        "\x8a\xbf\na\nb\nc\nd\ne\nf\ng\nh\n",
        "a\x8a\xbfz\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh\r\ni",
        "\xb6\r\na\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh",
        "a\r\n\x82\xa0\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh",
        "\x81\x40\r\na\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh"};
    static const int reloads[RELOADS] = {4, 12, 13, 13, 11, 24, 2};
    HWND mixed[MIXED];
    HWND app;
    HWND main_form;
    HWND form;
    HWND page;
    HWND hidden;
    HWND wide;
    HWND narrow[NARROW];
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(SCENARIO ": start\r\n");
    module = GetModuleHandleA(NULL);
    put_value("riched20", LoadLibraryA("RICHED20.DLL") != NULL);
    put("\r\n");
    last_key();
    small = pick_font(-12, 400);
    add("SakeForm", (HBRUSH)16);
    derive("RichEdit20A", "SakeViewer", 2, PAGE - 1);
    app = CreateWindowExA(0, "SakeForm", "app", 0x94CA0000u, 512, 384, 0, 0, NULL, NULL, module, NULL);
    watch(0, app, "app");
    page_brush = CreateSolidBrush(GetSysColor(5));
    face_brush = CreateSolidBrush(GetSysColor(15));
    quiet_wait();
    main_form = CreateWindowExA(0, "SakeForm", "main", 0x06CF0000u, 1, 95, 320, 240, app, NULL, module, NULL);
    form = CreateWindowExA(0, "SakeForm", "form", 0x06CA0000u, 214, 174, 596, 371, main_form, NULL, module, NULL);
    watch(1, form, "form");
    page = window("page", PAGE, "SakeForm", 0, WS_PAGE, "", 0, 0, 580, 332, form);
    hidden = field(2, "hidden", 0, 24, 487, 189, page);
    for (i = 0; i < (int)(sizeof(PARAGRAPHS) / sizeof(PARAGRAPHS[0])); i++) {
        const PARAGRAPH *one = &PARAGRAPHS[i];
        int at = append(0, one->before);
        int k;
        for (k = 0; k < one->count; k++) {
            at = append(at, "\x8a\xbf");
        }
        append(at, one->after);
        load(hidden, text);
        put_value("paragraph", (DWORD)i);
        put_value(" count", (DWORD)SendMessageA(hidden, EM_GETLINECOUNT, 0, 0));
        put_value(" second", (DWORD)SendMessageA(hidden, EM_LINEINDEX, 1, 0));
        put_value(" third", (DWORD)SendMessageA(hidden, EM_LINEINDEX, 2, 0));
        put("\r\n");
    }
    for (i = 1; i <= 24; i++) {
        load(hidden, lines(i));
        put_value("lines", (DWORD)i);
        put_value(" count", (DWORD)SendMessageA(hidden, EM_GETLINECOUNT, 0, 0));
        bar(hidden);
    }
    load(hidden, lines(3));
    put("shorter");
    bar(hidden);
    logging = 1;
    for (i = 0; i < RELOADS; i++) {
        call_begin("load");
        load(hidden, lines(reloads[i]));
        call_end("load", (DWORD)reloads[i]);
        put("reloaded");
        bar(hidden);
    }
    logging = 0;
    wide = field(3, "wide", 10, 10, 487, 189, page);
    load(wide, DOCUMENT);
    for (i = 0; i < NARROW; i++) {
        narrow[i] = field(4 + i, "narrow", 10 + 110 * i, 210, 100, 100, page);
        load(narrow[i], lines(counts[i]));
        put_value("narrow", (DWORD)i);
        bar(narrow[i]);
    }
    for (i = 0; i < MIXED; i++) {
        mixed[i] = field(11 + i, "mixed", 10 + (i < SHOWN ? 110 : 4) * i, 210, 100, 100, page);
        load(mixed[i], mixes[i]);
        put_value("mixed", (DWORD)i);
        put_value(" count", (DWORD)SendMessageA(mixed[i], EM_GETLINECOUNT, 0, 0));
        bar(mixed[i]);
    }
    reveal(wide);
    for (i = SHOWN; i < NARROW; i++) {
        reveal(narrow[i]);
    }
    for (i = 0; i < SHOWN; i++) {
        reveal(mixed[i]);
    }
    reveal(page);
    ShowWindow(form, 1);
    deliver();
    quiet_wait();
    picture("wide", form, 10, 10, 487, 189);
    for (i = SHOWN; i < NARROW; i++) {
        picture("narrow", form, 10 + 110 * i, 210, 100, 100);
    }
    for (i = 0; i < SHOWN; i++) {
        picture("mixed", form, 10 + 110 * i, 210, 100, 100);
    }
    put(SCENARIO ": end\r\n");
    ExitProcess(42);
}
