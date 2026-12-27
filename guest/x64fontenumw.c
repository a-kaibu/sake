/*
 * x64 の W の書体の列挙のゲスト。中身は guest/fontenumw.c と同じで、書体の行は初めの 16 件だけを書く (全ての行は 32 ビットの
 * 記録が確かめ、ここは x64 の呼び戻しの受け渡しを確かめる)。
 */
#define ROWS_MAX 16
#include "fontenumw.c"
