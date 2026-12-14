"""Parses MAME drivers' ROM_START blocks and SYST lines, matches the files with the archive's zips
by CRC. Writes sets.json: set -> {driver, parent, year, maker, title, config, files:[{region, file,
offset, size, crc, sha1, flags, found:[zip, member]}]}."""
import json, os, re, sys, zipfile, zlib, hashlib
src, roms, out = sys.argv[1:4]
sets = {}
for fn in sorted(os.listdir(src)):
    if not fn.endswith('.cpp'):
        continue
    text = open(os.path.join(src, fn), errors='replace').read()
    driver = fn[:-4].replace('_', '/', 1)
    for m in re.finditer(r'ROM_START\(\s*(\w+)\s*\)(.*?)ROM_END', text, re.S):
        name, body = m.group(1), m.group(2)
        region = None
        files = []
        for line in body.splitlines():
            r = re.search(r'ROM_REGION\w*\(\s*(0x[0-9a-fA-F]+|\d+)\s*,\s*"([^"]+)"', line)
            if r:
                region = r.group(2)
                continue
            l = re.search(r'(ROM_LOAD\w*|ROMX_LOAD)\(\s*"([^"]+)"\s*,\s*(0x[0-9a-fA-F]+)\s*,\s*(0x[0-9a-fA-F]+)\s*,\s*CRC\(([0-9a-fA-F]+)\)\s*SHA1\(([0-9a-fA-F]+)\)', line)
            if l:
                files.append(dict(region=region, file=l.group(2), offset=int(l.group(3), 16), size=int(l.group(4), 16), crc=l.group(5).lower(), sha1=l.group(6).lower(), flags=l.group(1)))
                continue
            c = re.search(r'(ROM_RELOAD|ROM_CONTINUE|ROM_FILL|ROM_COPY)\((.*)\)', line)
            if c and files:
                files[-1].setdefault('extra', []).append(c.group(1) + '(' + c.group(2).strip() + ')')
        sets[name] = dict(driver=driver, files=files)
    for m in re.finditer(r'^\s*SYST\(\s*(\d+)\s*,\s*(\w+)\s*,\s*(\w+)\s*,\s*\w+\s*,\s*(\w+)\s*,\s*\w+\s*,\s*\w+\s*,\s*\w+\s*,\s*"([^"]*)"\s*,\s*"([^"]*)"', text, re.M):
        year, name, parent, config, maker, title = m.groups()
        if name in sets:
            sets[name].update(year=int(year), parent=parent, config=config, maker=maker, title=title)
# CRC index of the archive
index = {}
for z in sorted(os.listdir(roms)):
    if not z.endswith('.zip'):
        continue
    with zipfile.ZipFile(os.path.join(roms, z)) as zf:
        for i in zf.infolist():
            index.setdefault('%08x' % i.CRC, []).append((z[:-4], i.filename))
for name, s in sets.items():
    for f in s['files']:
        f['found'] = index.get(f['crc'], [])
json.dump(sets, open(out, 'w'), indent=1)
print(len(sets), 'sets')
