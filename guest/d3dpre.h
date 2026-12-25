/* D3DPreprocess の測定の共通の部分: ソースを前処理し、答えの文と誤りの文を書く。 */
#ifndef SAKE_GUEST_D3DPRE_H
#define SAKE_GUEST_D3DPRE_H

#include "d3dreflect.h"

IMPORT DWORD WINAPI D3DPreprocess(const void *source, DWORD size, const char *name, const void *defines, const void *include, void **code, void **errors);

#define SOME(list) (sizeof list / sizeof list[0])
/* 書かれていないことの印。 */
#define KEPT ((void *)0xAAAAAAAAu)
/* D3D_COMPILE_STANDARD_FILE_INCLUDE。 */
#define STANDARD ((const void *)1)

/* 取り込めるソースの名前と中身。 */
static const char *const FILES[][2] = {
    {"a.h", "in a\n"},
    {"nest.h", "n1\n#include \"a.h\"\nn2 __FILE__ __LINE__\n"},
    {"empty.h", ""},
    {"once.h", "#pragma once\no\n"},
    {"mac.h", "#define M(x) <x>\n"},
    {"cond.h", "#if 1\nq\n"},
    {"tail.h", "t"},
    {"line.h", "#line 50 \"other\"\nl\n"},
    {"dir\\a.h", "one\n"},
    {"dir\\\\a.h", "two\n"},
    {"dir/a.h", "three\n"},
    {"self.h", "#include \"self.h\"\n"},
    {"err.h", "x\n#bogus\n"},
    {"nl.h", "\n"},
    {"blank.h", "\n\n"},
    {"def.h", "#define Q 5\n"},
    {"deferr.h", "#define\n"},
    {"openstr.h", "\"abc\n"},
    {"opencom.h", "/* x"},
    {"backslash.h", "a\\"},
    {"endif.h", "#endif\n"},
    {"macopen.h", "#define M(x) x\nM("},
    {"nestnone.h", "q\n#include \"none.h\"\nr\n"},
    {"inif.h", "#if 1\nq\n#else\n"},
    {"msg.h", "#pragma message(\"m\")\n"},
    {"warn.h", "#pragma warning(disable:5)\n"},
    {"crlf.h", "a\r\nb\r\n"},
    {"err2.h", "#error e\n"},
    {"nul.h", "a"},
    {"empty2.h", "/**/"},
    {"strerr.h", "#define S(x) #x\n\nS(a\\)\n"},
    {"open2.h", "a \"bc\nd"},
    {"num2.h", "a 99999999999999999999\n"},
    {"onep.h", "1) w\n"},
    {"else.h", "#else\n"},
    {"defn.h", "#define Q1 5\n#define Q2 6"},
    {"nestnest.h", "#include \"nest.h\"\n#include \"tail.h\""},
    {"dir\\\\file.h", "__FILE__\n"},
    {"dir\\file.h", "__FILE__\n"},
    {"sfalse.h", "sf\n"},
    {"L", "in\n#bogus\n"},
};
static DWORD opens, closes;

static int alike(const char *one, const char *other) {
    for (; *one != 0 && *one == *other; one++, other++) {
    }
    return *one == *other;
}

/* ID3DInclude の Open。初めの 6 回は、種類・名前・取り込む側の中身が NULL でないかを書く。 */
static DWORD WINAPI open(void *self, DWORD type, const char *name, const void *parent, const void **data, DWORD *bytes) {
    DWORD i;
    (void)self;
    if (opens++ < 6) {
        say(" <");
        hex(type);
        say(name);
        hex(parent != NULL);
        say(">");
    }
    *data = NULL;
    *bytes = 0;
    if (alike(name, "fail2.h")) {
        return 0x80070005;
    }
    if (alike(name, "null0.h")) {
        return 0;
    }
    for (i = 0; i < SOME(FILES); i++) {
        /* 長い名前は L で始まる。 */
        if (alike(name, FILES[i][0]) || (name[0] == 'L' && FILES[i][0][0] == 'L')) {
            *data = FILES[i][1];
            *bytes = length(FILES[i][1]);
            return alike(name, "sfalse.h") ? 1 : 0;
        }
    }
    return 0x80004005;
}

/* ID3DInclude の Close。初めの 6 回は、閉じるソースの名前を書く。 */
static DWORD WINAPI shut(void *self, const void *data) {
    DWORD i;
    (void)self;
    for (i = 0; i < SOME(FILES) && closes < 6; i++) {
        if (FILES[i][1] == data) {
            say(" </");
            say(FILES[i][0]);
            say(">");
        }
    }
    closes++;
    return 0;
}

static const void *const TABLE[] = {(const void *)open, (const void *)shut};
static const void *const *const handler = TABLE;

/* 文 `text` の `size` バイトを、制御の文字と ASCII でない文字を \ で表して書く。16 個より長く続く同じ文字は個数で書く。 */
static void escaped(const unsigned char *text, DWORD size) {
    char one[2] = {0, 0};
    DWORD i, run;
    for (i = 0; i < size; i += run) {
        for (run = 1; i + run < size && text[i + run] == text[i]; run++) {
        }
        one[0] = (char)text[i];
        if (run > 16) {
            say("{");
            say(one);
            hex(run);
            say("}");
            continue;
        }
        run = 1;
        if (text[i] == '\n') {
            say("\\n");
        } else if (text[i] == '\\') {
            say("\\\\");
        } else if (text[i] < 32 || text[i] >= 127) {
            say("\\x");
            hex(text[i]);
            say(";");
        } else {
            say(one);
        }
    }
}

/* `what` と、出力先 `blob` の中身を書いて手放す。 */
static void reveal(const char *what, void *blob) {
    say(what);
    if (blob == KEPT) {
        say(" kept");
    } else if (blob == NULL) {
        say(" none");
    } else {
        say(" |");
        escaped((const unsigned char *)CALL0(blob, 3), CALL0(blob, 4));
        say("|");
        CALL0(blob, 2);
    }
}

/* ソースを前処理し、答え・最後のエラー・取り込みの数・答えの文・誤りの文を書く。`outs` の 1 は答えの文、2 は誤りの文の出力先を渡す。 */
static void preprocess(const char *source, DWORD size, const char *name, const void *defines, const void *include, DWORD outs) {
    void *code = KEPT, *errors = KEPT;
    DWORD result, error;
    opens = closes = 0;
    SetLastError(0x1234);
    result = D3DPreprocess(source, size, name, defines, include, outs & 1 ? &code : NULL, outs & 2 ? &errors : NULL);
    error = GetLastError();
    hex(result);
    hex(error);
    if (opens != 0) {
        say(" files");
        hex(opens);
        hex(closes);
    }
    reveal("\r\n  ", code);
    reveal("\r\n  ", errors);
    say("\r\n");
}

#endif
