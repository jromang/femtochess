"""Writes crates/core/src/vintage.rs: for each vintage program of preferences::VINTAGE, its
family (MAME parent), maker (the brand, as the picker groups them), author, year and Elo (Randy's
catalogue for PicoChess). Usage: catalogue.py sets.json retro.ini"""
import json, re, sys
import os
repo = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..'))
sets = json.load(open(sys.argv[1]))
ini = open(sys.argv[2]).read()
elo = {}
for m in re.finditer(r'^\[(?:mame/)?([^\]]+)\]\n(.*?)(?=^\[|\Z)', ini, re.M | re.S):
    kv = dict(re.findall(r'^(\w[\w/ ]*?)\s*=\s*(.*)$', m.group(2), re.M))
    if kv.get('elo', '').strip().isdigit():
        elo[m.group(1).replace('arb_', '')] = int(kv['elo'])
elo.setdefault('gms30', elo.get('gms3')); elo.setdefault('gms40', elo.get('gms4'))
prefs = open(f'{repo}/crates/core/src/preferences.rs').read()
vintage = re.findall(r'"([^"]+)"', re.search(r'pub const VINTAGE: \[&str; \d+\] = \[(.*?)\];', prefs, re.S).group(1))
text = open(f'{repo}/crates/ui-model/src/text/machines.rs').read()
about = open(f'{repo}/crates/i18n/locales/en.ftl').read()
details = dict(re.findall(r'^vintage-about-(\w+) = (.*)$', about, re.M))
names = {key: (name, details[key]) for key, name in
         re.findall(r'"(\w+)" => "([^"]+)",', text) if key in vintage}
# Randy's schess entry loads the Classical Style cartridge.
for key, alias in [('strong', 'schessa'), ('hmss', 'schessc'), ('csss', 'schess')]:
    elo[key] = elo.get(alias)
elo.pop('schess', None)
names['turochamp'] = ('Turochamp 1948', "Turing and Champernowne's paper machine")
AUTHORS = [
    ('Lars Hjorth', 'U. Rathsman, L. Hjorth'), ('Richard Lang', 'R. Lang'), ("Lang's", 'R. Lang'),
    ('Ed Schröder', 'E. Schröder'), ('Spracklen', 'D. & K. Spracklen'), ('Kittinger', 'D. Kittinger'),
    ('Frans Morsch', 'F. Morsch'), ('Ulf Rathsman', 'U. Rathsman'), ('Kaplan and Craig Barnes', 'J. Kaplan, C. Barnes'),
    ('Mike Johnson', 'M. Johnson'), ('Broughton and Mark Taylor', 'D. Broughton, M. Taylor'), ('Mark Taylor', 'M. Taylor'),
    ('Peter Jennings', 'P. Jennings'), ('Turing and Champernowne', 'A. Turing, D. Champernowne'),
    ('Nitsche and Elmar Henne', 'T. Nitsche, E. Henne'), ('Intelligent Games', 'Intelligent Games'),
    ('Kaare Danielsen', 'K. Danielsen'), ('Intelligent Chess Software', 'Intelligent Chess Software'),
    ('Ron Nelson', 'R. Nelson'), ('Philidor Software', 'Philidor Software'), ('DataCash', 'DataCash Systems'),
    ('Applied Concepts', 'Applied Concepts'), ('Heuristic Software', 'Heuristic Software'), ('Teletape', 'J. Kaplan'),
    ('CompuChess', 'DataCash Systems'), ('Boris Master', 'Applied Concepts'), ('Rybinkin', 'V. Rybinkin'), ('H.G. Muller', 'H.G. Muller'),
    ('Worbs and Dieter Schultze', 'R. Worbs, D. Schultze'), ('Chess Challenger 10 C program', 'R. Nelson'), ('Sensory Chess Challenger 8', 'R. Nelson'),
]
def author(detail):
    for k, v in AUTHORS:
        if k in detail: return v
    return ''
MAKERS = [('Hegener', 'Mephisto'), ('Richard Lang', 'Mephisto'), ('Remote Control', 'Remote Control Systems'),
          ('Fidelity', 'Fidelity'), ('Novag', 'Novag'), ('SciSys', 'Saitek & SciSys'), ('Saitek', 'Saitek & SciSys'),
          ('Tandy', 'Saitek & SciSys'), ('CXG', 'CXG'), ('Newcrest', 'CXG'), ('Yeno', 'Yeno'), ('Princhess', 'Conchess'),
          ('Consumenta', 'Conchess'), ('Systemhuset', 'Conchess'), ('Chafitz', 'Applied Concepts'), ('Applied Concepts', 'Applied Concepts'),
          ('AVE', 'AVE Micro Systems'), ('Steve Braid', 'AVE Micro Systems'), ('Commodore', 'Commodore'), ('Conic', 'Conic'),
          ('Intelligent', 'Intelligent Games')]
def maker(s):
    if s in MAKER: return MAKER[s]
    if s in ('sargon25', 'sargon35', 'gms30', 'gms40', 'arbv2'): return 'AVE Micro Systems'
    if s in ('turochamp', 'microchess'): return ''
    m = (sets.get(s, {}).get('maker') or '')
    for k, v in MAKERS:
        if k.lower() in m.lower(): return v
    return m
FAMILY = {'granits': 'granits', 'sargon25': 'sargon25', 'sargon35': 'sargon35', 'gms30': 'gms30', 'gms40': 'gms40', 'arbv2': 'arbv2',
          'bupa': 'bup', 'bupb': 'bup', 'bupp': 'bup', 'bup25': 'bup', 'csce': 'csc', 'cscet': 'csc', 'berl32t8p': 'berlinp'}
MAKER = {'avrmax': 'Elektor', 'avrmaxg': 'Elektor', 'atm18mcc': 'Elektor', 'cc2schach': 'Elektor', 'smchess': 'Saitek & SciSys', 'tschess': 'Saitek & SciSys',
'chessmst': 'VEB Mikroelektronik', 'chessmsta': 'VEB Mikroelektronik', 'chessmstdm': 'VEB Mikroelektronik',
         'sc2': 'VEB Mikroelektronik', 'sc2a': 'VEB Mikroelektronik', 'slc1': 'Dieter Scheuschner', 'regence': 'France Double R',
'im01': 'Elektronika', 'im01t': 'Elektronika', 'im05': 'Elektronika', 'debutm': 'Energopribor', 'chesskng': 'I-Star',
'mephisto': 'Mephisto', 'mephistoa': 'Mephisto', 'mephisto1x': 'Mephisto', 'mephisto2': 'Mephisto', 'mephisto2a': 'Mephisto', 'mephisto2b': 'Mephisto',
         'mephistoe2': 'Mephisto', 'mephistoe2a': 'Mephisto', 'mephistoe2o': 'Mephisto', 'mephistoj': 'Mephisto', 'mephisto3': 'Mephisto', 'mephisto3a': 'Mephisto',
         'mephisto3b': 'Mephisto', 'mephisto3c': 'Mephisto', 'mephisto3d': 'Mephisto', 'mm1': 'Mephisto', 'mm1a': 'Mephisto', 'mmirage': 'Mephisto',
         'chesstrv': 'Saitek & SciSys', 'chesstrvi': 'Saitek & SciSys', 'ccdelta1': 'Saitek & SciSys', 'cp2000': 'Saitek & SciSys', 'exechess': 'Saitek & SciSys',
         'tchess': 'Tryom', 'mchess': 'Mattel', 'nmicro': 'Novag', 'nmicro2': 'Novag', 'ccmk1': 'Novag', 'cmpchess': 'DataCash Systems', 'cmpchess2': 'DataCash Systems',
         'cncchess': 'Conic', 'feldo': 'Fidelity', 'miniscc': 'Fidelity', 'classic': 'Fidelity', 'classica': 'Fidelity', 'gambitv': 'Fidelity',
'bup': 'Mephisto', 'bupa': 'Mephisto', 'bupb': 'Mephisto', 'bupp': 'Mephisto', 'bup25': 'Mephisto', 'mm4tk': 'Mephisto',
         'feagv11': 'Fidelity', 'cscet': 'Fidelity', 'csce': 'Fidelity'}
MAKER.update({s: 'Saitek & SciSys' for s in ('strong', 'csss', 'hmss', 'compan3', 'tmate')})
MAKER.update({'cac': 'Fidelity', 'fscc6': 'Fidelity'})
AUTHOR = {s: 'D. Kittinger' for s in ('const36', 'constq')}
AUTHOR.update({s: 'D. & K. Spracklen' for s in ('cscet', 'super9cc', 'feasbua', 'feasx', 'fscc9ps', 'fexcel12a', 'fexcel12', 'fexcel',
                                                 'fexcelpa', 'granits', 'feagpriv', 'chesstera', 'chesster', 'kishona', 'kishon')})
# Cartridges use their software-list names on the card.
for s in ('boris25', 'morphy', 'sandy', 'steinitz'):
    MAKER[s] = 'Applied Concepts'
    elo[s] = elo.get('ggm_' + s)
for s, alias in [('chess', 'intel02a'), ('chess2', 'intel02'), ('kblitzx', 'kblitz'),
                 ('kblitzxa', 'kblitza'), ('regency', 'kchal'), ('cougar', 'centurion')]:
    elo.setdefault(s, elo.get(alias))
FAMILY.update(dict(scpchessa='scpchess', excaltm='excal', kblitza='kblitz', kblitzx='kblitz',
                   kblitzxa='kblitz', cougar='centurion', gk2000a='gk2000', tatraina='tatrain',
                   schachak='chessac', ivanto='ivant', kchala='kchal', regency='kchal'))
for brand, keys in {
    'BREA': 'chess chess2', 'CXG': 'scpchess scpchessa cpchess2 pchess ch3008 slegend sjunior sroyal granada supra',
    'Chess King': 'master pmicrodx', 'Mephisto': 'excal excaltm mm6 schachak',
    'Saitek & SciSys': 'electrio mk12 kblitz kblitza kblitzx kblitzxa prisma gk2000a gk2100 gk2000 centurion cougar tatraina tatrain chessac',
    'Novag': 'sapphire sapphire2 diamond diamond2 sdiamond ssapphire zircon2 emerclp obsidian',
    'Excalibur': 'ivanto ivant igor egrandmas', 'Krypton': 'kchala kchal regency',
}.items():
    MAKER.update(dict.fromkeys(keys.split(), brand))
AUTHOR.update(dict.fromkeys('gk2000a gk2100 gk2000 centurion cougar tatraina tatrain chessac schachak mm6'.split(), 'F. Morsch'))
AUTHOR.update(dict.fromkeys('slegend kchala kchal regency'.split(), 'G. Horváth'))
AUTHOR.update(dict.fromkeys('electrio mk12 kblitz kblitza kblitzx kblitzxa prisma'.split(), 'Heuristic Software'))
AUTHOR.update(dict.fromkeys(['cpchess2', 'pmicrodx'], 'Intelligent Software'))
AUTHOR.update(dict.fromkeys('pchess sjunior sroyal granada supra'.split(), 'Intelligent Chess Software'))
AUTHOR.update(dict.fromkeys('ivanto ivant igor'.split(), 'R. Nelson'))
AUTHOR.update(dict.fromkeys('sapphire sapphire2 diamond diamond2 sdiamond ssapphire emerclp'.split(), 'D. Kittinger'))
MAKER.update(dict.fromkeys('osa_maestroa osa_maestro osa_analyst osa_bforce osa_sparc'.split(), 'Saitek & SciSys'))
AUTHOR.update(dict.fromkeys('osa_maestroa osa_maestro osa_analyst'.split(), 'J. Kaplan, C. Barnes'))
AUTHOR['osa_bforce'] = 'F. Morsch'
for group, versions in [('osa_maestroa', 'a2'), ('osa_maestrob1', 'b1 b2 b3'),
                        ('osa_maestroc1', 'c1 c2 c3'), ('osa_maestro', 'd2 dp dpp')]:
    for v in versions.split():
        name = 'osa_maestro' + v
        FAMILY[name] = group
        MAKER[name] = 'Saitek & SciSys'
        AUTHOR[name] = 'J. Kaplan, C. Barnes'
for group, versions in [('osa_analystb', 'b'), ('osa_analystc1', 'c1 c2 c3'),
                        ('osa_analyst', 'd1 dp dpp')]:
    for v in versions.split():
        name = 'osa_analyst' + v
        FAMILY[name] = group
        MAKER[name] = MAKER['osa_analyst']
        AUTHOR[name] = AUTHOR['osa_analyst']
AUTHOR["osa_sparc"] = "D. & K. Spracklen"
elo['osa_sparc'] = elo.get('sparc1')
FAMILY['osa_sparc512a'] = 'osa_sparc'
MAKER['osa_sparc512a'] = MAKER['osa_sparc']
AUTHOR['osa_sparc512a'] = AUTHOR['osa_sparc']
elo['osa_sparc512a'] = elo['osa_sparc']
elo['osa_maestroa'] = elo.get('maestroa1')
FAMILY.update(dict.fromkeys('tascr30a tascr30b tascr30g'.split(), 'tascr30'))
FAMILY.update(risc2500a='risc2500', mrisca='mrisc')
for card in ('fcc20', 'fcc36', 'fcc10', 'fcc15'):
    FAMILY[card] = 'fcc20'
    MAKER[card] = 'Tasc'
    AUTHOR[card] = 'M. Derksen'
MAKER.update(dict.fromkeys('risc2500 risc2500a'.split(), 'Saitek & SciSys'))
MAKER.update(dict.fromkeys('montreux mrisc mrisca mrisc2'.split(), 'Mephisto'))
MAKER.update(dict.fromkeys('tascr30 tascr30a tascr30b tascr30g'.split(), 'Tasc'))
AUTHOR.update(dict.fromkeys('risc2500 risc2500a montreux tascr30 tascr30a tascr30b'.split(), 'J. de Koning'))
AUTHOR.update(dict.fromkeys('mrisc mrisca mrisc2 tascr30g'.split(), 'E. Schröder'))
for suffix in ('', 'a', 'b', 'g'):
    r40 = 'tascr40' + suffix
    FAMILY[r40] = 'tascr40'
    MAKER[r40] = 'Tasc'
    AUTHOR[r40] = AUTHOR['tascr30' + suffix]
# Keep the trainer variants and the two processor versions of Mini Sensory
# under the same headings after regenerating the picker.
# The CB-Emu A2/8 was dropped from MAME after 0.254.
FAMILY['concams8'] = 'concams'
MAKER['concams8'] = 'Conchess'
AUTHOR['concams8'] = 'U. Rathsman'
elo['concams8'] = 1940  # CB-Emu Programs.txt
# Accelerated Milano variants from CB-Emu's Programs.txt.
FAMILY.update(milano10='milano', milanoa10='milano', nshort10='nshort', nshort20='nshort')
MAKER.update(dict.fromkeys('milano10 milanoa10 nshort10 nshort20'.split(), 'Mephisto'))
elo.update(milano10=2065, milanoa10=2065, nshort10=2090, nshort20=2150)
# Modified D++ sets from CB-Emu's Programs.txt.
FAMILY.update(coronax='corona', tkingx='stratos')
MAKER.update(coronax='Saitek & SciSys', tkingx='Saitek & SciSys')
elo.update(coronax=1930, tkingx=1890)
# Conic 7012 and its modified version in CB-Emu's Programs.txt.
FAMILY['cncchess2x'] = 'cncchess2'
MAKER['cncchess2x'] = 'Conic'
AUTHOR.update(cncchess2='Stephen Chen', cncchess2x='Stephen Chen')
elo['cncchess2x'] = 1070
# Chess Challenger 1 with the modified display in CB-Emu's Programs.txt.
FAMILY['cc1x'] = 'cc1'
MAKER['cc1x'] = 'Fidelity'
AUTHOR['cc1x'] = 'R. Nelson'
elo['cc1x'] = 810
# Double-speed Berlin variants in CB-Emu's Programs.txt.
for berlin in ('berl16_oc', 'berl16a_oc', 'berl16l_oc'):
    FAMILY[berlin] = 'berl16'
    MAKER[berlin] = 'Mephisto'
    AUTHOR[berlin] = 'R. Lang'
    elo[berlin] = 2220 if berlin == 'berl16l_oc' else 2230
# Mephisto 68020 modules at 24 MHz in CB-Emu's Programs.txt.
for module, rating in [('port32', 2240), ('port32a', 2240), ('port32b', 2240),
                       ('lyon32', 2270), ('van32', 2260), ('lond32', 2280)]:
    variant = module + '_oc'
    FAMILY[variant] = 'port32' if module.startswith('port32') else module
    MAKER[variant] = 'Mephisto'
    AUTHOR[variant] = 'R. Lang'
    elo[variant] = rating
# CB-Emu pairs Elite programs with different RAM sizes and clock rates.
for elite, rating in [('feagv2', 2045), ('feagv3', 2050), ('feagv6', 2125),
                      ('feagv6_oc', 2145), ('feagv7a_oc', 2155), ('feagv7c_oc', 2155)]:
    FAMILY[elite] = 'feagv4'
    MAKER[elite] = 'Fidelity'
    AUTHOR[elite] = 'D. & K. Spracklen'
    elo[elite] = rating
# Apply the CB-Emu V9 ratings by CPU speed across the four program revisions.
for v9 in ('feagv9', 'feagv9a', 'feagv9b', 'feagv9c'):
    for profile, rating in ((v9, 2160), (v9 + '_oc', 2180)):
        FAMILY[profile] = 'feagv4'
        MAKER[profile] = 'Fidelity'
        AUTHOR[profile] = 'D. & K. Spracklen'
        elo[profile] = rating
# The Genius 66 MHz profiles use the original 33 MHz program images.
for genius in ('gen32_oc', 'gen32a_oc', 'gen32l_oc'):
    FAMILY[genius] = 'gen32'
    MAKER[genius] = 'Mephisto'
    AUTHOR[genius] = 'R. Lang'
    elo[genius] = 2395 if genius == 'gen32l_oc' else 2400
FAMILY.update(slc1a='slc1', miniscco='miniscc', cac_z8='cac')
MAKER.update(lc80e='VEB Mikroelektronik', poly880s='VEB Polytechnik',
             slc1a='Dieter Scheuschner', cncchess3='Conic')
MAKER.update(dict.fromkeys('miniscco cac_z8 cbo_z8'.split(), 'Fidelity'))
AUTHOR.update(dict.fromkeys('miniscco cac_z8 cbo_z8 poly880s slc1a'.split(), 'R. Nelson'))
def family(s):
    if s in FAMILY: return FAMILY[s]
    p = sets.get(s, {}).get('parent') or '0'
    return s if p == '0' or p not in vintage else p
def year(s):
    y = re.search(r'(\d{4})$', names[s][0])
    if y: return int(y.group(1))
    return int(sets.get(s, {}).get('year') or 0)
rows = []
missing = []
for s in vintage:
    if s not in names: missing.append(s); continue
    n, d = names[s]
    rows.append((s, family(s), maker(s), AUTHOR.get(s) or author(d), year(s), elo.get(s)))
assert not missing, missing
out = '''//! What the vintage programs' picker shows of each: the program family it belongs to (MAME's parent
//! set: its versions and dumps are one program), the maker (a group heading, descriptive use of
//! the brand: FemtoChess is not affiliated with these makers), the author, the year and the
//! strength. The Elo ratings are Randy's catalogue for PicoChess (RandyR99/mame_for_picochess,
//! GPL-3.0); the names and descriptions are in `ui-model`'s texts.

/// A vintage program, as the picker groups and sorts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VintageProgram {
    /// Its name in the preferences (MAME's set, or `turochamp`, `microchess`).
    pub set: &'static str,
    /// The program it is a version of: the set of the family's parent.
    pub family: &'static str,
    /// Who made the machine, for the picker's groups (empty: none, or a program without one),
    /// written alike in every language ("Saitek & SciSys").
    pub maker: &'static str,
    /// Who wrote the program, short (empty if unknown).
    pub author: &'static str,
    pub year: u16,
    /// Its strength, if rated.
    pub elo: Option<u16>,
}

/// Every vintage program of [`crate::preferences::VINTAGE`], in its order.
pub static PROGRAMS: [VintageProgram; %d] = [
''' % len(rows)
for s, f, mk, a, y, e in rows:
    out += f'''    VintageProgram {{
        set: "{s}",
        family: "{f}",
        maker: "{mk}",
        author: "{a}",
        year: {y},
        elo: {f"Some({e})" if e else "None"},
    }},
'''
out += '''];

/// The program named `set` in the preferences.
pub fn program(set: &str) -> Option<&'static VintageProgram> {
    PROGRAMS.iter().find(|p| p.set == set)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::VINTAGE;

    #[test]
    fn every_vintage_program_is_in_the_catalogue_in_order() {
        let sets: Vec<&str> = PROGRAMS.iter().map(|p| p.set).collect();
        assert_eq!(sets, VINTAGE);
        for p in &PROGRAMS {
            assert!(program(p.family).is_some(), "{}: family {}", p.set, p.family);
            assert!(p.year >= 1948, "{}", p.set);
        }
    }
}
'''
open(f'{repo}/crates/core/src/vintage.rs', 'w').write(out)
import collections
print(len(rows), 'programs;', len({r[1] for r in rows}), 'families;', sum(1 for r in rows if r[5]), 'with Elo;', sum(1 for r in rows if not r[3]), 'without author')
print(collections.Counter(r[2] for r in rows).most_common())
print('no author:', [r[0] for r in rows if not r[3]])
