//! One lease per linked image, on the two arenas that hold the code the JITs publish
//! ([`femtochess_board_logic::pool`]).
use femtochess_board_logic::pool::Pool;

const PAGE: usize = 4096;
pub(crate) const BYTES: usize = 2 * 1024 * 1024;
pub(crate) const SRAM: usize = 32 * 1024;
const LINE: usize = 64;
/// Both arenas have as many units.
const UNITS: usize = BYTES / PAGE;
const _: () = assert!(SRAM / LINE == UNITS);

pub(crate) type Lease = femtochess_board_logic::pool::Lease<UNITS>;

static LINES: Pool<UNITS> = Pool::new(LINE);
static PAGES: Pool<UNITS> = Pool::new(PAGE);

/// Whole pages of the PSRAM's arena.
pub(crate) fn psram(bytes: usize) -> Option<Lease> {
    PAGES.lease(bytes)
}

/// Whole cache lines of the SRAM's arena.
pub(crate) fn sram(bytes: usize) -> Option<Lease> {
    LINES.lease(bytes)
}
