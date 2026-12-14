"""Adds known ROMs to crates/retro/src/rom.rs (KNOWN) and tools/installer/roms.json.
Usage: python3 add_roms.py 'set|name|file|size|crc32|sha1|sha256' ..."""
import json, re, sys
import os
repo = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..'))
rows = [a.split('|') for a in sys.argv[1:]]
# roms.json
p = f'{repo}/tools/installer/roms.json'
d = json.load(open(p))
for set_, name, file, size, crc, sha1, sha256 in rows:
    assert not any(r['set'] == set_ and r['file'] == file for r in d['roms']), (set_, file)
    d['roms'].append({"set": set_, "name": name, "file": file, "size": int(size), "crc32": crc, "sha1": sha1, "sha256": sha256})
raw = open(p).read()
indent = 2 if raw.startswith('{\n  "') else 1
open(p, 'w').write(json.dumps(d, indent=indent, ensure_ascii=False) + '\n')
# rom.rs
p = f'{repo}/crates/retro/src/rom.rs'
s = open(p).read()
m = re.search(r'pub static KNOWN: \[KnownRom; (\d+)\] = \[', s)
n = int(m.group(1)) + len(rows)
s = s[:m.start()] + f'pub static KNOWN: [KnownRom; {n}] = [' + s[m.end():]
end = s.index('\n];', m.start())
entries = ''
for set_, name, file, size, crc, sha1, sha256 in rows:
    c = int(crc, 16)
    entries += f'''
    KnownRom {{
        set: "{set_}",
        name: "{name}",
        file: "{file}",
        size: {size},
        crc32: 0x{c >> 16:04x}_{c & 0xffff:04x},
        sha256: hex32("{sha256}"),
    }},'''
s = s[:end] + entries + s[end:]
open(p, 'w').write(s)
print('added', len(rows), 'KNOWN now', n)
