/*
 * 16 ビットの単位を順に調べ、同じ組 (二つの 16 ビットの値) が続く単位を一行 `<札><初め>-<終わり>=<上の値>/<下の値>` にまとめる部品 (row.h の後に取り込む)。
 */
static DWORD held, held_first, held_last, holding;

/* 続く並びを書いて閉じる。 */
static void close(const char *label) {
    if (holding) {
        add_text(label);
        add_number(held_first);
        add('-');
        add_number(held_last);
        add('=');
        add_number(held >> 16);
        add('/');
        add_number(held & 0xFFFFu);
        finish();
        holding = 0;
    }
}

/* 前の単位と組が同じなら並びを伸ばし、違えば新しい並びを始める。 */
static void note(const char *label, DWORD unit, DWORD pair) {
    if (holding && held == pair && held_last + 1 == unit) {
        held_last = unit;
        return;
    }
    close(label);
    held = pair;
    held_first = held_last = unit;
    holding = 1;
}
