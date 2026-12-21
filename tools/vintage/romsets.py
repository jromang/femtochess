"""Parses MAME drivers' ROM_START blocks and SYST/COMP lines, matches the files with the archive's zips
by CRC. Writes sets.json: set -> {driver, parent, year, maker, title, config, files:[{region, file,
offset, size, crc, sha1, flags, found:[zip, member]}]}."""
import json, os, re, sys, zipfile
import xml.etree.ElementTree as ET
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
    # Resolve shared chips before SYST so each machine keeps its own wiring and title.
    for alias, parent in re.findall(r'^\s*#define\s+rom_(\w+)\s+rom_(\w+)\b', text, re.M):
        if parent in sets and alias not in sets:
            sets[alias] = dict(driver=driver, files=sets[parent]['files'])
    for m in re.finditer(r'^\s*(?:SYST|COMP)\(\s*(\d+)\s*,\s*(\w+)\s*,\s*(\w+)\s*,\s*\w+\s*,\s*(\w+)\s*,\s*\w+\s*,\s*\w+\s*,\s*\w+\s*,\s*"((?:\\.|[^"\\])*)"\s*,\s*"([^"]*)"', text, re.M):
        year, name, parent, config, maker, title = m.groups()
        if name in sets:
            sets[name].update(year=int(year), parent=parent, config=config, maker=maker.replace(r'\"', '"'), title=title)
# The SLC 1 offers alternative BIOS images, each a complete program.
if 'slc1' in sets:
    slc = sets['slc1']
    alternate = [chip for chip in slc['files'] if chip['crc'] == '1f122a85']
    if alternate:
        slc['files'] = [chip for chip in slc['files'] if chip not in alternate]
        sets['slc1a'] = dict(slc, parent='slc1', files=alternate, title='SLC 1 (SC 1 v2)')
# Cartridges have no ROM_START block. Ignore reloads and non-chess software.
for system, driver, carts in [
    ('fidel_msc', 'fidelity/msc', {'cac', 'cbo'}),
    ('ggm', 'appliedconcepts/ggm', {'boris25', 'morphy', 'sandy', 'steinitz'}),
    ('intellect02', 'ussr/intellect02', {'chess', 'chess2'}),
]:
    path = os.path.join(src, system + '.xml')
    if not os.path.exists(path):
        continue
    for cart in ET.parse(path).findall('software'):
        name = cart.get('name')
        if name not in carts:
            continue
        files = [dict(region='rom', file=r.get('name'), offset=int(r.get('offset', '0'), 0),
                      size=int(r.get('size'), 0), crc=r.get('crc'), sha1=r.get('sha1'), flags='ROM_LOAD')
                 for r in cart.findall('./part/dataarea/rom[@crc]')]
        if system == 'fidel_msc':
            if 'miniscco' not in sets:
                continue
            # The Z8 starts in its internal ROM and selects the low bank of the module.
            # Keep the existing MCS-48 set "cac" separate.
            name += '_z8'
            files = sets['miniscco']['files'] + files
        sets[name] = dict(driver=driver, parent='0', year=int(cart.findtext('year')),
                          config=system, maker=cart.findtext('publisher'),
                          title=cart.findtext('description'), files=files)
# MAME aliases and the names used for the same dumps in CB-Emu.
for alias, parent in [('sc80', 'lc80e'), ('sc880', 'poly880s'), ('slc10', 'poly880s'),
                      ('cougar', 'centurion'), ('kblitzx', 'kblitz'),
                      ('kblitzxa', 'kblitza'), ('regency', 'kchal')]:
    if parent in sets and alias not in sets:
        sets[alias] = dict(sets[parent], parent=parent)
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
