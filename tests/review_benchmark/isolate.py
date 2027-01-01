"""Run the fixed test payload in a separate macOS sandbox on a temporary copy."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

def run_case(python, root, program):
    python = Path(python).resolve()
    root = Path(root).resolve()
    # No inherited environment variables, write access, network, target CLIs, or external data.
    allow = [str(python.parent.parent), str(root), '/System/Library', '/usr/lib', '/usr/share/locale',
             '/private/var/db/timezone']
    profile = ('(version 1)(deny default)(import "dyld-support.sb")(allow sysctl-read)(allow process-exec (literal '
               + json.dumps(str(python)) + '))(allow file-read* file-map-executable '
               + ''.join('(subpath ' + json.dumps(p) + ')' for p in allow)
               + '(literal "/dev/random")(literal "/dev/urandom")(literal "/dev/null"))')
    prelude = '''import sys,resource,os
resource.setrlimit(resource.RLIMIT_CPU, (5,5))
resource.setrlimit(resource.RLIMIT_NOFILE,(64,64))
sys.dont_write_bytecode = True
sys.path.insert(0,sys.argv[1])
'''
    return subprocess.run(['/usr/bin/sandbox-exec','-p',profile,str(python),'-I','-B','-S','-c',
                           prelude+program,str(root)], cwd=root, timeout=10, capture_output=True,
                          text=True,env={'LC_ALL':'C','PYTHONUTF8':'1'})

if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as d:
        p=run_case(sys.argv[1], d, """
import socket, json, re, xml.etree.ElementTree as ET
def forbidden(fn):
    try: fn()
    except PermissionError: return True
    return False
print(json.dumps(dict(
    write_blocked=forbidden(lambda:open('probe','w')),
    read_blocked=forbidden(lambda:open('/etc/hosts')),
    network_blocked=forbidden(lambda:socket.socket().bind(('127.0.0.1',0))),
    child_blocked=forbidden(lambda:os.posix_spawn('/usr/bin/true',['true'],{})))))
""")
        print(p.returncode,p.stdout,p.stderr[:600])
        assert p.returncode==0 and all(json.loads(p.stdout).values())
