"""Identify the module that holds the turn-action history.

The jumpdump run showed the walk-turn action ids (401 large-turn, 402 turn-left,
403 turn-right) being appended to a stride-0x28 ring at module+0x34, where the
module is `[ChrIns+0x1FF8] -> +0x10`.  This script prints that module's vtable and
the first words of the structure so the class can be named offline.
"""
import ctypes
import ctypes.wintypes as wt
import struct
import sys

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.OpenProcess.restype = wt.HANDLE
PROCESS_VM_READ = 0x0010
PROCESS_QUERY_INFORMATION = 0x0400
WORLD_DATA = 0x143D7A1E0


class PROCESSENTRY32(ctypes.Structure):
    _fields_ = [
        ('dwSize', wt.DWORD), ('cntUsage', wt.DWORD), ('th32ProcessID', wt.DWORD),
        ('th32DefaultHeapID', ctypes.c_void_p), ('th32ModuleID', wt.DWORD),
        ('cntThreads', wt.DWORD), ('th32ParentProcessID', wt.DWORD),
        ('pcPriClassBase', ctypes.c_long), ('dwFlags', wt.DWORD),
        ('szExeFile', ctypes.c_char * 260),
    ]


def find_pid(name='sekiro.exe'):
    snap = k32.CreateToolhelp32Snapshot(2, 0)
    entry = PROCESSENTRY32()
    entry.dwSize = ctypes.sizeof(PROCESSENTRY32)
    ok = k32.Process32First(snap, ctypes.byref(entry))
    pid = None
    while ok:
        if entry.szExeFile.decode('latin1').lower() == name:
            pid = entry.th32ProcessID
            break
        ok = k32.Process32Next(snap, ctypes.byref(entry))
    k32.CloseHandle(snap)
    return pid


class Proc:
    def __init__(self, pid):
        self.handle = k32.OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION, False, pid)

    def read(self, addr, size):
        buf = ctypes.create_string_buffer(size)
        got = ctypes.c_size_t()
        ok = k32.ReadProcessMemory(self.handle, ctypes.c_void_p(addr), buf, size, ctypes.byref(got))
        return buf.raw if ok and got.value == size else None

    def u64(self, addr):
        raw = self.read(addr, 8)
        return struct.unpack('<Q', raw)[0] if raw else None


def main():
    pid = find_pid()
    if not pid:
        print('sekiro.exe not running')
        return 1
    p = Proc(pid)
    world = p.u64(WORLD_DATA)
    player = p.u64(world + 0x88) if world else None
    bag = p.u64(player + 0x1FF8) if player else None
    if not bag:
        print('not resolved')
        return 1
    print(f'world={world:#x} player={player:#x} bag={bag:#x}')
    for slot in range(0, 0x10):
        off = slot * 8
        module = p.u64(bag + off)
        if not module:
            continue
        head = p.read(module, 0x10)
        if not head:
            continue
        words = struct.unpack('<4I', head)
        vtable = struct.unpack('<Q', head[:8])[0]
        note = ''
        # a plausible vtable pointer lives in the image (0x14xxxxxx) and is 8-aligned
        if 0x140000000 <= vtable < 0x144300000 and vtable % 8 == 0:
            note = '  <-- looks like a vtable'
        print(f'bag+{off:#04x} = {module:#x}  head=[{words[0]:#010x} {words[1]:#010x} '
              f'{words[2]:#010x} {words[3]:#010x}]  vt={vtable:#x}{note}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
