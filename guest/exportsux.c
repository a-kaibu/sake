/*
 * guest/exports.c と同じ書き方で、uxtheme.dll が export する名前を全て書くゲスト (体験版 c02c の Inno Setup の子 trial.tmp は
 * Delphi の Themes で uxtheme.dll の関数を GetProcAddress で引く)。guest/exports.golden と別の時に測ったので別の golden に置く。
 */
#define EXPORTS_NAME "exportsux"
static const char *const dlls[] = {
    "uxtheme.dll",
};
#include "exports.c"
