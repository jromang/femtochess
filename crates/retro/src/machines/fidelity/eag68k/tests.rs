//! What the boards hand their translators, with programs made up for it.

use super::{Machine, Map, Model};
use crate::cpu::bus68k;
use crate::rom::VerifiedSet;
use m68k::Processor;

#[test]
fn elite_2265_maps_only_the_installed_hash_ram() {
    for (model, archive, bytes) in [
        (Model::EagV2, "feagv4b", 128 * 1024),
        (Model::EagV3, "feagv4a", 512 * 1024),
        (Model::Eag2265B, "feagv4a", 1024 * 1024),
        (Model::Eag2265C, "feagv4b", 1024 * 1024),
    ] {
        assert_eq!(crate::rom::archive_set(model.set()), archive);
        assert_eq!(model.clock(), 16_000_000);
        let mut m = Machine::new(model, &VerifiedSet::blank(model.set()));
        let mut hash = m.hash.lock();
        let mut bus = m.mem.bus(&mut m.pins, &mut m.io, &mut hash);
        let base = 0x20_0000;
        let end = base + bytes;
        assert_eq!(bus.span(base).unwrap().0.len(), bytes as usize);
        let (last, wait) = bus.writable(end - 1).unwrap();
        assert_eq!((last.len(), wait), (1, 0));
        last[0] = 0xa5;
        assert_eq!(bus.span(end - 1).unwrap().0, &[0xa5]);
        assert!(bus.span(end).is_none());
        assert!(bus.writable(end).is_none());
    }
}

#[test]
fn elite_2325_uses_the_profile_clock_and_hash_ram() {
    for (model, archive, mhz, kib) in [
        (Model::EagV6, "feagv7b", 20, 512),
        (Model::EagV6Fast, "feagv7b", 25, 512),
        (Model::Eag2325C, "feagv7b", 20, 1024),
        (Model::Eag2325B, "feagv7a", 20, 1024),
        (Model::Eag2325BFast, "feagv7a", 28, 1024),
        (Model::Eag2325D, "feagv7c", 20, 1024),
        (Model::Eag2325DFast, "feagv7c", 28, 1024),
    ] {
        assert_eq!(crate::rom::archive_set(model.set()), archive);
        assert!(
            matches!(model.hardware().chip.processor(), Processor::M68k(cpu) if cpu.model == m68k::Model::M68020)
        );
        assert_eq!(model.clock(), bus68k::m68020_clock(mhz * 1_000_000));
        let mut m = Machine::new(model, &VerifiedSet::blank(model.set()));
        let mut hash = m.hash.lock();
        let mut bus = m.mem.bus(&mut m.pins, &mut m.io, &mut hash);
        let end = 0x20_0000 + kib * 1024;
        bus.writable(end - 1).expect("last hash byte").0[0] = 0xa5;
        assert_eq!(bus.span(end - 1).expect("hash RAM").0, &[0xa5]);
        assert!(bus.span(end).is_none());
        assert!(bus.writable(end).is_none());
    }
}

#[test]
fn elite_v9_runs_each_v7_program_on_a_68030() {
    for (base, fast, archive) in [
        (Model::EagV9, Model::EagV9Fast, "feagv7"),
        (Model::EagV9A, Model::EagV9AFast, "feagv7a"),
        (Model::EagV9B, Model::EagV9BFast, "feagv7b"),
        (Model::EagV9C, Model::EagV9CFast, "feagv7c"),
    ] {
        for (model, mhz) in [(base, 32), (fast, 40)] {
            assert_eq!(Model::of_set(model.set()), Some(model));
            assert_eq!(crate::rom::archive_set(model.set()), archive);
            assert!(
                matches!(model.hardware().chip.processor(), Processor::M68k(cpu) if cpu.model == m68k::Model::M68030)
            );
            assert_eq!(model.clock(), bus68k::m68020_clock(mhz * 1_000_000));
            let map = Map::of(&model.hardware(), model);
            assert_eq!((map.fast_base, map.fast_len), (0x80_0000, 0x8000));
            assert_eq!((map.hash_base, map.hash_len), (0x20_0000, 0x10_0000));
        }
    }
}
