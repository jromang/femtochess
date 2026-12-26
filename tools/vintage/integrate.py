"""Adds the vintage programs and levels (preferences.rs), names (text.rs), English
descriptions (en.ftl) and known ROM names (rom.rs and tools/installer/roms.json).
Usage: python3 integrate.py spec.json
spec = {"after": "<set already in VINTAGE>", "machines": [{"set", "name", "detail"}...],
        "levels": {"CONST": {"sets": [...], "rows": "level(...), ..."}}}"""
import json, re, sys
import os
repo = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..'))
spec = json.load(open(sys.argv[1]))
machines = spec['machines']
sets = [m['set'] for m in machines]

def rust_str(s):
    return '"' + s.replace('\\', '\\\\').replace('"', '\\"') + '"'

# preferences.rs
p = f'{repo}/crates/core/src/preferences.rs'
s = open(p).read()
m = re.search(r'pub const VINTAGE: \[&str; (\d+)\] = \[\n(.*?)\n\];', s, re.S)
items = re.findall(r'"([^"]+)"', m.group(2))
for x in sets:
    assert x not in items, f'{x} already in VINTAGE'
at = items.index(spec['after']) + 1
items[at:at] = sets
body = '\n'.join(f'    "{x}",' for x in items)
s = s[:m.start()] + f'pub const VINTAGE: [&str; {len(items)}] = [\n{body}\n];' + s[m.end():]
consts, arms = '', ''
covered = set()
for name, lv in spec['levels'].items():
    if 'reuse' in lv:
        name = lv['reuse']
        assert f'const {name}:' in s, name
    else:
        rows = [r.strip() for r in re.findall(r'level\([^)]*\([^)]*\)\)', lv['rows'])]
        assert rows, name
        consts += f'    const {name}: [VintageLevel; {len(rows)}] = [\n' + ''.join(f'        {r},\n' for r in rows) + '    ];\n'
    arms += '        ' + ' | '.join(f'"{x}"' for x in lv['sets']) + f' => &{name},\n'
    covered |= set(lv['sets'])
missing = set(sets) - covered
assert not missing, f'no levels for {missing}'
i = s.index('    match program {\n        "microchess" => &MICROCHESS,')
s = s[:i] + consts + s[i:]
i = s.index('        _ => &[],\n    }\n}', i)
s = s[:i] + arms + s[i:]
open(p, 'w').write(s)

# machines.rs
p = f'{repo}/crates/ui-model/src/text/machines.rs'
s = open(p).read()
i = s.index('        _ => "Turochamp 1948",')
add = ''.join(f'        "{m["set"]}" => {rust_str(m["name"])},\n' for m in machines)
s = s[:i] + add + s[i:]
open(p, 'w').write(s)
p = f'{repo}/crates/i18n/locales/en.ftl'
s = open(p).read()
i = s.index('vintage-about-turochamp =')
add = ''.join(f'vintage-about-{m["set"]} = {m["detail"]}\n' for m in machines)
s = s[:i] + add + s[i:]
open(p, 'w').write(s)

# rom.rs and roms.json: the names
p = f'{repo}/crates/retro/src/rom.rs'
s = open(p).read()
names = {m['set']: m['name'] for m in machines}
for x, name in names.items():
    s, k = re.subn(r'(set: "%s",\n\s*name: )"(?:[^"\\]|\\.)*",' % re.escape(x), lambda mm: mm.group(1) + rust_str(name) + ',', s)
    assert k, f'{x} not in KNOWN'
open(p, 'w').write(s)
p = f'{repo}/tools/installer/roms.json'
raw = open(p).read()
d = json.loads(raw)
for r in d['roms']:
    if r['set'] in names:
        r['name'] = names[r['set']]
indent = 2 if raw.startswith('{\n  "') else 1
open(p, 'w').write(json.dumps(d, indent=indent, ensure_ascii=False) + '\n')
print(f'{len(sets)} machines added after {spec["after"]}; VINTAGE now {len(items)}')
