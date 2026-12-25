#!/usr/bin/env python3
"""体験版の写しを、インストーラーが入れた後の置き方にする (docs/trial-installs.tsv)。

  trial_install.py <docs/trial-installs.tsv> <sha> <写しのディレクトリ>
      台帳に sha の行があれば、書いてあるファイルだけを写しに残し、ほかのファイルと空になったディレクトリを消す。
      書いてあるファイルが写しに無ければ、何も消さずに落ちる。行が無ければ写しに触れない。
"""

import os
import sys


def read_installs(path):
    """台帳を sha からファイルの集まりへの辞書にする。"""
    installs = {}
    with open(path, encoding="utf-8") as file:
        for line in file:
            line = line.rstrip("\n")
            if not line or line.startswith("#"):
                continue
            fields = line.split("\t")
            if len(fields) != 2 or not all(fields):
                raise ValueError(f"{path}: 欄が 2 つでない行: {line}")
            sha, name = fields
            if name.startswith("/") or ".." in name.split("/"):
                raise ValueError(f"{path}: {sha} の {name} が書庫の中のパスでない")
            files = installs.setdefault(sha, set())
            if name in files:
                raise ValueError(f"{path}: {sha} の {name} が二度ある")
            files.add(name)
    return installs


def install(kept, work):
    """写し work に kept のファイルだけを残す。"""
    missing = sorted(name for name in kept if not os.path.isfile(os.path.join(work, name)))
    if missing:
        raise ValueError(f"{work} に無いファイル: {'、'.join(missing)}")
    for directory, _, names in os.walk(work, topdown=False):
        for name in names:
            path = os.path.join(directory, name)
            if os.path.relpath(path, work).replace(os.sep, "/") not in kept:
                os.remove(path)
        if directory != work and not os.listdir(directory):
            os.rmdir(directory)


def main(argv):
    if len(argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    ledger, sha, work = argv
    kept = read_installs(ledger).get(sha)
    if kept is not None:
        install(kept, work)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
