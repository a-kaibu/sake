/*
 * guest/tabtext.c の x64 版。ExtTextOutA と TextOutA で一字ずつ描く場面は、x64 の呼び出しの口が無いので持たない。
 */
#define TABBED_ONLY
#include "tabtext.c"
