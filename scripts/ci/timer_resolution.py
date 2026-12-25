"""Windows 実機の時計の割り込みが既定の間隔 (15.625 ミリ秒) になるまで待つ (guest/sleepgrid.golden の前提)。

割り込みの間隔は機械で一つで、他のプロセスが timeBeginPeriod で細かくしている間は、頼んでいないプロセスの待ちも早く
解ける (CI の runner で Sleep(1) が 2 ミリ秒で解けた)。その間の測りは既定の分解能の測りではない。間隔が変わるたびに
値を出し、時間内に既定へ戻らなければ失敗する。

`--after` は測った直後に一度だけ問い、既定でなければ失敗する。測る前の確認の直後に他のプロセスが細かくすると、確認を
通った測りも既定の分解能の測りにならない (PR #223 の CI で sleep1.run が 0 になった)。
"""

import sys
import time

DEFAULT = 156250  # 100 ナノ秒の単位
LIMIT_SECONDS = 90
# 既定のまま続いたことを確かめる回数 (0.1 秒ごと)。
STEADY = 10


def settle(query, sleep, limit=LIMIT_SECONDS):
    """`query()` が STEADY 回続けて DEFAULT になれば True。変わった値を (経過秒, 値) の列で返す。"""
    seen, steady, waited = [], 0, 0.0
    while waited <= limit:
        now = query()
        if not seen or seen[-1][1] != now:
            seen.append((round(waited, 1), now))
        steady = steady + 1 if now == DEFAULT else 0
        if steady >= STEADY:
            return True, seen
        sleep(0.1)
        waited += 0.1
    return False, seen


def current():
    """NtQueryTimerResolution の今の間隔。"""
    import ctypes

    coarsest, finest, actual = ctypes.c_ulong(), ctypes.c_ulong(), ctypes.c_ulong()
    status = ctypes.WinDLL("ntdll").NtQueryTimerResolution(ctypes.byref(coarsest), ctypes.byref(finest), ctypes.byref(actual))
    if status != 0:
        raise OSError(f"NtQueryTimerResolution: {status:#x}")
    return actual.value


def self_test():
    """既定なら通り、細かいままなら落ち、途中で細かくなれば数え直す。"""
    nothing = lambda _: None
    assert settle(lambda: DEFAULT, nothing) == (True, [(0.0, DEFAULT)])
    assert settle(lambda: 10000, nothing, 1)[0] is False
    values = iter([DEFAULT] * (STEADY - 1) + [10000] + [DEFAULT] * STEADY)
    assert settle(lambda: next(values), nothing)[0] is True
    assert next(values, None) is None


if __name__ == "__main__":
    self_test()
    if sys.argv[1:] == ["--after"]:
        now = current()
        print(f"測った直後の時計の割り込みの間隔 (100 ナノ秒): {now}")
        sys.exit(0 if now == DEFAULT else 1)
    settled, history = settle(current, time.sleep)
    print("時計の割り込みの間隔 (100 ナノ秒):", " ".join(f"{at}秒={value}" for at, value in history))
    if not settled:
        print(f"{LIMIT_SECONDS} 秒待っても既定の {DEFAULT} に戻らない (他のプロセスが細かくしている)", file=sys.stderr)
        sys.exit(1)
