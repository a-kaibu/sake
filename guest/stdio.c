/*
 * C のランタイムの流れの縦断シナリオ (msvcrt.dll の fopen・fread・fwrite・fgets ほか):
 *
 * - 文字の形で書くと LF が CR LF になり、ftell は CR を数える。読むと CR LF が LF になり、^Z で終わる。
 * - 緩衝 (4096 バイト) の境に CR LF がかかっても一つの LF になり、ftell はファイルの位置を返す。
 * - ungetc・fseek (始め・今・終わり、負の位置、知らない動かし方)・追記・読み書き ("r+b")。
 * - 読むだけの流れへの書き込みは失敗して ferror が立つ。無いファイルは errno ENOENT。
 * - setvbuf・_fileno・_setmode・_fdopen・freopen、stdout への書き出し (文字の形)。
 * - 最後に stdout に書きかけのまま ExitProcess で終わり、書き出されるかを見る。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

static char buffer[8192];

static void signed_line(const char *name, int value) {
    line(name, (DWORD)value);
}

/* 読んだバイトを、CR・LF・^Z を書き換えて一行に書く。 */
static void show(const char *name, const char *bytes, size_t n) {
    char text[200];
    size_t i;
    size_t at = 0;
    for (i = 0; i < n && at + 4 < sizeof(text); i++) {
        char c = bytes[i];
        if (c == '\r') {
            text[at++] = '<';
            text[at++] = 'C';
            text[at++] = '>';
        } else if (c == '\n') {
            text[at++] = '<';
            text[at++] = 'L';
            text[at++] = '>';
        } else if (c == 26) {
            text[at++] = '<';
            text[at++] = 'Z';
            text[at++] = '>';
        } else {
            text[at++] = c;
        }
    }
    text[at] = 0;
    put(name);
    put("=");
    put(text);
    put("\r\n");
}

static void write_binary(const char *name, const char *bytes, size_t n) {
    FILE *f = fopen(name, "wb");
    fwrite(bytes, 1, n, f);
    fclose(f);
}

static void read_binary(const char *label, const char *name) {
    FILE *f = fopen(name, "rb");
    size_t n = fread(buffer, 1, sizeof(buffer), f);
    signed_line(label, (int)n);
    show(label, buffer, n);
    fclose(f);
}

static void text_mode(void) {
    FILE *f = fopen("stdio.txt", "w");
    line("write.open", (DWORD)(f != NULL));
    signed_line("write.fputs", fputs("one\ntwo\n", f));
    signed_line("write.tell_lines", (int)ftell(f));
    signed_line("write.fputc", fputc('x', f));
    signed_line("write.fwrite", (int)fwrite("ab\ncd", 1, 5, f));
    signed_line("write.tell", (int)ftell(f));
    signed_line("write.close", fclose(f));
    read_binary("write.bytes", "stdio.txt");

    f = fopen("stdio.txt", "r");
    while (fgets(buffer, sizeof(buffer), f) != NULL) {
        show("read.line", buffer, strlen(buffer));
        signed_line("read.tell", (int)ftell(f));
    }
    line("read.eof_flag", (DWORD)(f->_flag & 0x10));
    signed_line("read.getc_at_end", fgetc(f));
    signed_line("read.close", fclose(f));
}

static void ctrl_z(void) {
    FILE *f;
    size_t n;
    write_binary("stdio.z", "a\r\nb\x1a" "c\r\n", 8);
    f = fopen("stdio.z", "r");
    n = fread(buffer, 1, 10, f);
    signed_line("z.count", (int)n);
    show("z.text", buffer, n);
    signed_line("z.getc", fgetc(f));
    signed_line("z.tell", (int)ftell(f));
    fclose(f);
}

/* 4095 個の x、CR LF、y: 一度目の読み込みは CR で終わり、次の LF を覗いて一つの LF にする。 */
static void boundary(void) {
    FILE *f;
    int c;
    int count = 0;
    int lines = 0;
    memset(buffer, 'x', 4095);
    buffer[4095] = '\r';
    buffer[4096] = '\n';
    buffer[4097] = 'y';
    write_binary("stdio.big", buffer, 4098);
    f = fopen("stdio.big", "r");
    while (count < 4095) {
        fgetc(f);
        count++;
    }
    signed_line("big.tell_before_lf", (int)ftell(f));
    c = fgetc(f);
    signed_line("big.lf", c);
    signed_line("big.tell_after_lf", (int)ftell(f));
    while ((c = fgetc(f)) != EOF) {
        count++;
        if (c == '\n') {
            lines++;
        }
    }
    signed_line("big.rest", count - 4095);
    signed_line("big.rest_lines", lines);
    signed_line("big.tell_end", (int)ftell(f));
    fclose(f);
}

static void seeking(void) {
    FILE *f = fopen("stdio.txt", "r");
    signed_line("unget.first", fgetc(f));
    signed_line("unget.push", ungetc('Z', f));
    signed_line("unget.tell", (int)ftell(f));
    signed_line("unget.again", fgetc(f));
    signed_line("unget.eof", ungetc(EOF, f));
    signed_line("seek.set", fseek(f, 5, SEEK_SET));
    fgets(buffer, sizeof(buffer), f);
    show("seek.set.line", buffer, strlen(buffer));
    signed_line("seek.cur", fseek(f, -4, SEEK_CUR));
    fgets(buffer, sizeof(buffer), f);
    show("seek.cur.line", buffer, strlen(buffer));
    signed_line("seek.end", fseek(f, 0, SEEK_END));
    signed_line("seek.end.tell", (int)ftell(f));
    *_errno() = 0;
    signed_line("seek.negative", fseek(f, -100, SEEK_SET));
    signed_line("seek.negative.errno", *_errno());
    *_errno() = 0;
    signed_line("seek.method", fseek(f, 0, 7));
    signed_line("seek.method.errno", *_errno());
    fclose(f);

    f = fopen("stdio.txt", "a");
    signed_line("append.fputs", fputs("end\n", f));
    signed_line("append.tell", (int)ftell(f));
    fclose(f);
    read_binary("append.bytes", "stdio.txt");

    f = fopen("stdio.txt", "r+b");
    signed_line("update.read", (int)fread(buffer, 1, 3, f));
    signed_line("update.seek", fseek(f, 0, SEEK_SET));
    signed_line("update.write", (int)fwrite("ONE", 1, 3, f));
    signed_line("update.flush", fflush(f));
    signed_line("update.seek_back", fseek(f, 0, SEEK_SET));
    signed_line("update.reread", (int)fread(buffer, 1, 5, f));
    show("update.text", buffer, 5);
    fclose(f);
}

static void failures(void) {
    FILE *f = fopen("stdio.txt", "r");
    signed_line("readonly.fputc", fputc('a', f));
    line("readonly.ferror", (DWORD)ferror(f));
    fclose(f);
    *_errno() = 0;
    line("missing.null", (DWORD)(fopen("stdio-missing.txt", "r") == NULL));
    signed_line("missing.errno", *_errno());
    *_errno() = 0;
    line("mode.null", (DWORD)(fopen("stdio.txt", "x") == NULL));
    signed_line("mode.errno", *_errno());
}

static void buffers(void) {
    static char mine[64];
    FILE *f = fopen("stdio.txt", "r");
    FILE *g;
    signed_line("setvbuf.small", setvbuf(f, NULL, _IOFBF, 1));
    signed_line("setvbuf.mine", setvbuf(f, mine, _IOFBF, sizeof(mine)));
    signed_line("setvbuf.first", fgetc(f));
    signed_line("setvbuf.bufsiz", f->_bufsiz);
    signed_line("setvbuf.cnt", f->_cnt);
    line("setvbuf.base_is_mine", (DWORD)(f->_base == mine));
    signed_line("setvbuf.none", setvbuf(f, NULL, _IONBF, 0));
    signed_line("setvbuf.none.bufsiz", f->_bufsiz);
    signed_line("setvbuf.none.next", fgetc(f));
    setbuf(f, NULL);
    signed_line("setbuf.next", fgetc(f));
    signed_line("fileno.stdout", _fileno(stdout));
    signed_line("setmode.binary", _setmode(_fileno(f), _O_BINARY));
    signed_line("setmode.text", _setmode(_fileno(f), _O_TEXT));
    *_errno() = 0;
    signed_line("setmode.bad", _setmode(1999, _O_TEXT));
    signed_line("setmode.bad.errno", *_errno());
    g = _fdopen(_fileno(f), "r");
    line("fdopen.ok", (DWORD)(g != NULL));
    signed_line("fdopen.same_fd", g->_file == f->_file);
    signed_line("fdopen.next", fgetc(g));
    fclose(f);
    f = fopen("stdio.txt", "r");
    g = freopen("stdio2.txt", "w", f);
    line("freopen.same", (DWORD)(g == f));
    signed_line("freopen.fputs", fputs("re\n", g));
    fclose(g);
    read_binary("freopen.bytes", "stdio2.txt");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("stdio: start\r\n");
    line("iob.stdin.file", (DWORD)stdin->_file);
    line("iob.stdout.file", (DWORD)stdout->_file);
    line("iob.stderr.file", (DWORD)stderr->_file);
    line("iob.stdout.flag", (DWORD)stdout->_flag);
    text_mode();
    ctrl_z();
    boundary();
    seeking();
    failures();
    buffers();
    if (freopen("stdio2.txt", "rb", stdin) == NULL) {
        ExitProcess(1);
    }
    signed_line("stdin.getchar", getchar());
    signed_line("stdin.second", getchar());
    signed_line("stdin.cr", getchar());
    signed_line("stdin.lf", getchar());
    signed_line("stdin.eof", getchar());
    signed_line("stdout.fputs", fputs("stdout=via stdio\n", stdout));
    signed_line("stdout.fflush", fflush(stdout));
    put("stdio: done\r\n");
    fputs("stdio: buffered at exit\n", stdout);
    ExitProcess(42);
}
