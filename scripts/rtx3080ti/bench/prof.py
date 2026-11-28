# Reads a VICTORY_PROFILE file and prints where one thread's time goes, by
# function (self = innermost frame, total = anywhere in the stack), with
# symbols from the exe's PDB through dbghelp.
#   py -3 -I prof.py <profile file> <exe> <thread name substring> [top N]
import ctypes, ctypes.wintypes as W, sys, collections, re

prof, exe, want = sys.argv[1], sys.argv[2].replace('/', '\\'), sys.argv[3]
top = int(sys.argv[4]) if len(sys.argv) > 4 else 40

dbg = ctypes.WinDLL('dbghelp.dll')
proc = W.HANDLE(0x1234)
dbg.SymSetOptions(0x2 | 0x10)  # undname, load lines
if not dbg.SymInitializeW(proc, re.sub(r'[\/][^\/]*$', '', exe), False):
    sys.exit('SymInitialize failed')
dbg.SymLoadModuleExW.restype = ctypes.c_uint64
dbg.SymLoadModuleExW.argtypes = [W.HANDLE, W.HANDLE, W.LPCWSTR, W.LPCWSTR, ctypes.c_uint64, W.DWORD, ctypes.c_void_p, W.DWORD]
BASE = 0x140000000
if not dbg.SymLoadModuleExW(proc, None, exe, None, BASE, 0, None, 0):
    sys.exit('SymLoadModuleEx failed')

class SYM(ctypes.Structure):
    _fields_ = [('SizeOfStruct', W.ULONG), ('TypeIndex', W.ULONG), ('Reserved', ctypes.c_uint64 * 2),
                ('Index', W.ULONG), ('Size', W.ULONG), ('ModBase', ctypes.c_uint64), ('Flags', W.ULONG),
                ('Value', ctypes.c_uint64), ('Address', ctypes.c_uint64), ('Register', W.ULONG),
                ('Scope', W.ULONG), ('Tag', W.ULONG), ('NameLen', W.ULONG), ('MaxNameLen', W.ULONG),
                ('Name', ctypes.c_char * 1024)]
dbg.SymFromAddr.argtypes = [W.HANDLE, ctypes.c_uint64, ctypes.POINTER(ctypes.c_uint64), ctypes.POINTER(SYM)]
exe_mod = re.sub(r'.*[\\/]', '', exe).lower()
cache = {}
def name(frame):
    if frame in cache:
        return cache[frame]
    mod, _, off = frame.rpartition('+')
    out = frame
    if mod.lower() == exe_mod:
        s = SYM(); s.SizeOfStruct = 88; s.MaxNameLen = 1000
        d = ctypes.c_uint64()
        if dbg.SymFromAddr(proc, BASE + int(off, 16), ctypes.byref(d), ctypes.byref(s)):
            out = s.Name.decode(errors='replace')
            out = re.sub(r'<[^<>]*>', '', re.sub(r'<[^<>]*>', '', out))  # drop generics
    elif mod.lower().startswith('victory-image'):
        out = 'title+' + off
    else:
        out = mod
    cache[frame] = out
    return out

names = {}
self_t = collections.Counter(); tot = collections.Counter(); via = collections.Counter(); n = 0
for line in open(prof, encoding='utf-8', errors='replace'):
    if line.startswith('thread '):
        p = line.rstrip('\n').split(' ', 5)
        if len(p) >= 6: names[p[1]] = p[5]
    elif line.startswith('stack '):
        _, tid, phase, count, frames = line.rstrip('\n').split(' ', 4)
        if want not in names.get(tid, ''):
            continue
        c = int(count); n += c
        fs = [name(f) for f in frames.split(';') if f]
        if not fs: continue
        self_t[fs[0]] += c
        for f in set(fs): tot[f] += c
        if not fs[0].startswith(('title+',)) and ('+' not in fs[0] and not fs[0][:1].isalpha() or fs[0].endswith('.dll') or fs[0].endswith('.DLL')):
            own = next((f for f in fs if not (f.endswith('.dll') or f.endswith('.DLL'))), '?')
            via[fs[0] + ' <- ' + own] += c
print(f'{n} samples of threads matching {want!r}')
print('--- self')
for k, v in self_t.most_common(top): print(f'{100*v/n:5.1f}%  {k[:150]}')
print('--- total (in stack)')
for k, v in tot.most_common(top): print(f'{100*v/n:5.1f}%  {k[:150]}')
print('--- system/driver time, by our first caller')
for k, v in via.most_common(top): print(f'{100*v/n:5.1f}%  {k[:170]}')
