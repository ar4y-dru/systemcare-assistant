#!/bin/sh
# This test installs and removes dummy packages only in the disposable QEMU guest.
set -eu
export LC_ALL=C
test -f /etc/systemcare-test-cleanup
work=$(mktemp -d)
cd "$work"
sh /usr/local/bin/systemcare-vm-cleanup-fixtures
leaf=systemcare-test-leaf

installed() {
  dpkg-query -W -f='${binary:Package}\t${Version}\t${Status}\n' |
    awk -F '\t' '$3 == "install ok installed" {print $1 "\t" $2}' | sort
}
installed >before
systemcare cleanup --preview --json "$leaf" >preview.json
python3 - <<'PY'
import json
from pathlib import Path

preview = json.loads(Path("preview.json").read_text(encoding="utf-8"))
assert [pkg["name"] for pkg in preview["packages"]] == ["systemcare-test-leaf"], preview
assert preview["estimated_bytes"] == 12288, preview
PY
if systemcare cleanup --preview systemcare-test-base >blocked.log 2>&1; then
  echo 'Removing the base package alone must be refused' >&2
  exit 1
fi
grep -F "$leaf" blocked.log
installed >after-preview
cmp before after-preview
echo SYSTEMCARE_CLEANUP_PREVIEW_PASS

run_remove() {
  python3 - "$1" "$leaf" <<'PY'
import errno
import os
import pty
import select
import signal
import sys
import time

answer, leaf = sys.argv[1:]
pid, terminal = pty.fork()
if pid == 0:
    os.execlp("systemcare", "systemcare", "cleanup", "--remove", leaf)

replies = [("Введите «да»".encode(), answer.encode())]
if answer == "yes":
    replies.append((b"Do you want to continue?", b"y"))
buffer = b""
deadline = time.monotonic() + 60
try:
    while True:
        seconds = deadline - time.monotonic()
        if seconds <= 0 or not select.select([terminal], [], [], seconds)[0]:
            raise TimeoutError("waiting for interactive cleanup")
        try:
            chunk = os.read(terminal, 4096)
        except OSError as error:
            if error.errno == errno.EIO:
                break
            raise
        if not chunk:
            break
        sys.stdout.buffer.write(chunk)
        sys.stdout.buffer.flush()
        buffer = (buffer + chunk)[-4096:]
        if replies and replies[0][0] in buffer:
            os.write(terminal, replies.pop(0)[1] + b"\n")
            buffer = b""
except BaseException:
    try:
        os.kill(pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    raise
finally:
    os.close(terminal)
    _, status = os.waitpid(pid, 0)
assert not replies or replies[0][0] == b"Do you want to continue?", "missing app confirmation"
raise SystemExit(os.waitstatus_to_exitcode(status))
PY
}

run_remove no >cancel.log || { cat cancel.log; exit 1; }
grep -F 'Очистка отменена.' cancel.log
installed >after-cancel
cmp before after-cancel
echo SYSTEMCARE_CLEANUP_CANCEL_PASS

run_remove yes
installed >after-remove
grep -q "^${leaf}[[:space:]]" before
awk -v leaf="$leaf" '$1 != leaf' before >expected
cmp expected after-remove
for name in systemcare-test-base systemcare-test-keep; do
  grep -qx fixture "/usr/share/$name/file"
done
test ! -e "/usr/share/$leaf/file"
echo SYSTEMCARE_CLEANUP_EXACT_REMOVE_PASS
