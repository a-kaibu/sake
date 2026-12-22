/* 同じ機械で動く他のプロセスが動かす値 (一時ファイルの番号・二つの時計の割り込み) の性質を確かめる書き方。
 *
 * 他のプロセスが間に入ると、性質が一度だけ外れて見えることがある (CI の Windows はゲストを並べて動かす)。外れを一度でも見たかではなく、
 * 限られた回数のうちに成り立つかを書く。sake の実装の誤りなら何度試しても外れるので、記録との違いに残る。 */
#ifndef SAKE_GUEST_AGAIN_H
#define SAKE_GUEST_AGAIN_H

#define TRIES 64

/* `once` が TRIES 回のうちに 1 を返すか。 */
static int again(int (*once)(void)) {
    int i;
    for (i = 0; i < TRIES; i++) {
        if (once()) {
            return 1;
        }
    }
    return 0;
}

#endif
