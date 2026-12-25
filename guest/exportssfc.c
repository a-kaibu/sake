/*
 * guest/exports.c と同じ書き方で、sfc.dll が export する名前を全て書くゲスト (体験版 c02c の Inno Setup は、写す先が守られたシステムの
 * ファイルかを、GetProcAddress で引いた SfcIsFileProtected に尋ねる)。guest/exports.golden と別の時に測ったので別の golden に置く。
 */
#define EXPORTS_NAME "exportssfc"
static const char *const dlls[] = {
    "sfc.dll",
};
#include "exports.c"
