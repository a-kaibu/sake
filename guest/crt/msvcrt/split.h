/*
 * コマンド行を引数に分ける関数を、単位の型ごとに作るひな型。startup.c が bytes.h と units.h の名前で一度ずつ取り込む。
 *
 * - UNIT: 単位の型。
 * - ARGV_SPLIT: 作る関数の名前。
 */

/* Windows の msvcrt のコマンド行の分け方。実行ファイルの名前は、引用の外の空白かタブまでで、" は
 * 引用を切り替えるだけで写さない (\ を特別に扱わない。"C:\x"y は C:\xy)。引数は空白とタブで区切り、2n 個の \ と " は n 個の
 * \ と引用の切り替え、2n+1 個の \ と " は n 個の \ と文字の "。引用の中の "" は文字の " を一つ置いて
 * 引用を終える。argv と文字を一つの塊に置き、引数の数を返す。マルチバイトの先頭バイトを区別しない。 */
static void ARGV_SPLIT(const UNIT *text, UNIT **argv, UNIT *args, int *count, size_t *chars) {
    const UNIT *p = text;
    int inquote;
    int copy;
    unsigned int slashes;
    *count = 1;
    *chars = 0;
    if (argv != NULL) {
        *argv++ = args;
    }
    {
        UNIT c;
        inquote = 0;
        do {
            if (*p == '"') {
                inquote = !inquote;
                c = *p++;
                continue;
            }
            ++*chars;
            if (args != NULL) {
                *args++ = *p;
            }
            c = *p++;
        } while (c != 0 && (inquote || (c != ' ' && c != '\t')));
        if (c == 0) {
            p--;
        } else if (args != NULL) {
            *(args - 1) = 0;
        }
    }
    inquote = 0;
    for (;;) {
        while (*p == ' ' || *p == '\t') {
            ++p;
        }
        if (*p == 0) {
            break;
        }
        if (argv != NULL) {
            *argv++ = args;
        }
        ++*count;
        for (;;) {
            copy = 1;
            slashes = 0;
            while (*p == '\\') {
                ++p;
                ++slashes;
            }
            if (*p == '"') {
                if (slashes % 2 == 0) {
                    if (inquote && p[1] == '"') {
                        p++;
                    } else {
                        copy = 0;
                    }
                    inquote = !inquote;
                }
                slashes /= 2;
            }
            while (slashes-- != 0) {
                if (args != NULL) {
                    *args++ = '\\';
                }
                ++*chars;
            }
            if (*p == 0 || (!inquote && (*p == ' ' || *p == '\t'))) {
                break;
            }
            if (copy) {
                if (args != NULL) {
                    *args++ = *p;
                }
                ++*chars;
            }
            ++p;
        }
        if (args != NULL) {
            *args++ = 0;
        }
        ++*chars;
    }
    if (argv != NULL) {
        *argv = NULL;
    }
}
