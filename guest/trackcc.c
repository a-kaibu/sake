/*
 * comctl32 の _TrackMouseEvent の縦断シナリオ。user32 の TrackMouseEvent と同じことを guest/track.c の筋書きのまま問い、
 * guest/track.golden と同じ答えになるかを確かめる。
 */
#define TrackMouseEvent _TrackMouseEvent
#include "track.c"
