//! LIM EMS page frame for real-mode DOS. Each physical window is 16 KiB.
//! Keep resident bytes in conventional guest RAM so DOS can transfer
//! files straight into a window and snapshots see the same data.
use super::{AX, Arc, BIOS, BX, DX, Halt, Memory, V20, addr};

pub(super) const DEVICE: &[u8; 8] = b"EMMXXXX0";
// Regular file handles occupy 5..=20. DOS clients probe the character
// device with open, IOCTL and close before invoking INT 67h.
pub(super) const DEVICE_HANDLE: u16 = 21;

const SEGMENT: u16 = 0xe000;
pub(super) const BASE: usize = SEGMENT as usize * 16;
const PAGE: usize = 16 * 1024;
const WINDOWS: usize = 4;
const END: usize = BASE + WINDOWS * PAGE;
// Battle Chess 4000 uses 64 pages for overlays and graphics and sizes
// its hash table to the free count. Leave it 512 KiB on the CoreP4X.
const PAGES: u16 = 96;
const HANDLES: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Handle(usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Page {
    handle: Handle,
    logical: usize,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
struct Mapping {
    page: Page,
    dirty: bool,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Allocation {
    pages: Vec<Option<Arc<Vec<u8>>>>,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Manager {
    handles: [Option<Allocation>; HANDLES],
    windows: [Option<Mapping>; WINDOWS],
}

#[derive(Clone, Copy, Debug)]
#[repr(u8)]
enum Status {
    InvalidHandle = 0x83,
    Unsupported = 0x84,
    OutOfHandles = 0x85,
    TooLarge = 0x87,
    OutOfPages = 0x88,
    Empty = 0x89,
    InvalidPage = 0x8a,
    InvalidWindow = 0x8b,
}

impl Manager {
    fn free(&self) -> u16 {
        PAGES
            - self
                .handles
                .iter()
                .flatten()
                .map(|h| h.pages.len() as u16)
                .sum::<u16>()
    }

    fn handle(&self, id: u16) -> Result<Handle, Status> {
        let i = usize::from(id)
            .checked_sub(1)
            .ok_or(Status::InvalidHandle)?;
        self.handles
            .get(i)
            .and_then(Option::as_ref)
            .ok_or(Status::InvalidHandle)?;
        Ok(Handle(i))
    }

    fn allocation(&self, handle: Handle) -> Result<&Allocation, Status> {
        self.handles
            .get(handle.0)
            .and_then(Option::as_ref)
            .ok_or(Status::InvalidHandle)
    }

    fn allocate(&mut self, count: u16) -> Result<u16, Status> {
        if count == 0 {
            return Err(Status::Empty);
        }
        if count > PAGES {
            return Err(Status::TooLarge);
        }
        if count > self.free() {
            return Err(Status::OutOfPages);
        }
        let index = self
            .handles
            .iter()
            .position(Option::is_none)
            .ok_or(Status::OutOfHandles)?;
        let mut pages = Vec::new();
        pages
            .try_reserve_exact(usize::from(count))
            .map_err(|_| Status::OutOfPages)?;
        pages.resize(usize::from(count), None);
        self.handles[index] = Some(Allocation { pages });
        Ok(index as u16 + 1)
    }

    fn release(&mut self, id: u16) -> Result<(), Status> {
        let handle = self.handle(id)?;
        for slot in &mut self.windows {
            if slot.is_some_and(|m| m.page.handle == handle) {
                *slot = None;
            }
        }
        self.handles[handle.0] = None;
        Ok(())
    }

    fn select(&self, id: u16, logical: u16) -> Result<Option<Page>, Status> {
        if logical == u16::MAX {
            return Ok(None);
        }
        let handle = self.handle(id)?;
        let logical = usize::from(logical);
        if logical >= self.allocation(handle)?.pages.len() {
            return Err(Status::InvalidPage);
        }
        Ok(Some(Page { handle, logical }))
    }

    fn alias(&self, page: Page, except: usize) -> Option<usize> {
        self.windows
            .iter()
            .enumerate()
            .find_map(|(i, m)| (i != except && m.is_some_and(|m| m.page == page)).then_some(i))
    }

    fn save(&mut self, page: Page, data: &[u8]) -> Result<(), Status> {
        let slot = self
            .handles
            .get_mut(page.handle.0)
            .and_then(Option::as_mut)
            .and_then(|h| h.pages.get_mut(page.logical))
            .ok_or(Status::InvalidPage)?;
        if let Some(buf) = slot.as_mut().and_then(Arc::get_mut) {
            buf.copy_from_slice(data);
        } else {
            let mut buf = Vec::new();
            buf.try_reserve_exact(PAGE)
                .map_err(|_| Status::OutOfPages)?;
            buf.extend_from_slice(data);
            *slot = Some(Arc::new(buf));
        }
        Ok(())
    }

    fn map(&mut self, mem: &mut Memory, index: usize, logical: u16, id: u16) -> Result<(), Status> {
        let old = *self.windows.get(index).ok_or(Status::InvalidWindow)?;
        let page = self.select(id, logical)?;
        if old.map(|m| m.page) == page {
            return Ok(());
        }
        let at = BASE + index * PAGE;
        if let Some(m) = old
            && m.dirty
            && self.alias(m.page, index).is_none()
        {
            self.save(m.page, &mem.ram[at..at + PAGE])?;
        }
        let Some(page) = page else {
            self.windows[index] = None;
            return Ok(());
        };
        // A second view of a dirty page must see its current bytes even
        // when the backing copy belongs to an earlier snapshot.
        let dirty = if let Some(other) = self.alias(page, index) {
            let start = BASE + other * PAGE;
            mem.copy_within(start, at, PAGE)
                .map_err(|_| Status::InvalidWindow)?;
            self.windows[other].is_some_and(|m| m.dirty)
        } else {
            let buf = mem.edit(at, PAGE).map_err(|_| Status::InvalidWindow)?;
            if let Some(data) = self
                .allocation(page.handle)?
                .pages
                .get(page.logical)
                .and_then(Option::as_ref)
            {
                buf.copy_from_slice(data);
            } else {
                buf.fill(0);
            }
            false
        };
        self.windows[index] = Some(Mapping { page, dirty });
        Ok(())
    }

    fn service(&mut self, mem: &mut Memory, cpu: &mut V20, ah: u8) -> Result<(), Status> {
        let id = cpu.regs[DX];
        let count = cpu.regs[BX];
        match ah {
            0x40 => {}
            0x41 => cpu.regs[BX] = SEGMENT,
            0x42 => {
                cpu.regs[BX] = self.free();
                cpu.regs[DX] = PAGES;
            }
            0x43 => cpu.regs[DX] = self.allocate(count)?,
            0x44 => self.map(mem, usize::from(cpu.regs[AX] as u8), count, id)?,
            0x45 => self.release(id)?,
            0x46 => cpu.set_al(0x40),
            0x4b => cpu.regs[BX] = self.handles.iter().flatten().count() as u16,
            // Handle 0 belongs to DOS. Its size must remain stable as the
            // game allocates pages. No upper memory blocks use this pool.
            0x4c if id == 0 => cpu.regs[BX] = 0,
            0x4c => cpu.regs[BX] = self.allocation(self.handle(id)?)?.pages.len() as u16,
            _ => return Err(Status::Unsupported),
        }
        Ok(())
    }
}

impl Memory {
    pub(super) fn install_ems(&mut self) -> Result<(), Halt> {
        if self.ram.len() < END {
            return Err(Halt::Refused);
        }
        // DOS clients test the device name at offset 10 of INT 67h's segment.
        self.edit(addr(BIOS, 10) as usize, DEVICE.len())?
            .copy_from_slice(DEVICE);
        self.ems = Some(Box::default());
        Ok(())
    }

    pub(super) fn expanded(&mut self, cpu: &mut V20, ah: u8) {
        if let Some(mut ems) = self.ems.take() {
            let status = ems.service(self, cpu, ah);
            self.ems = Some(ems);
            cpu.set_ah(status.map_or_else(|e| e as u8, |()| 0));
        }
    }

    #[inline]
    pub(super) fn written(&mut self, start: usize, len: usize) {
        if start < END && start.saturating_add(len) > BASE && self.ems.is_some() {
            self.mirror(start, start.saturating_add(len).min(END));
        }
    }

    #[inline(never)]
    fn mirror(&mut self, start: usize, end: usize) {
        let Some(ems) = self.ems.as_mut() else {
            return;
        };
        // A transfer across aliased windows writes the last view last.
        // Work backwards so those bytes win in every view.
        for i in (0..WINDOWS).rev() {
            let at = BASE + i * PAGE;
            let first = start.max(at);
            let last = end.min(at + PAGE);
            if first >= last {
                continue;
            }
            let Some(mapped) = ems.windows[i] else {
                continue;
            };
            for (j, m) in ems.windows.iter_mut().enumerate() {
                if let Some(other) = m
                    && other.page == mapped.page
                {
                    other.dirty = true;
                    if i != j {
                        let dest = BASE + j * PAGE + (first - at);
                        self.ram.copy_within(first..last, dest);
                        #[cfg(feature = "i386-jit")]
                        self.marks.edit(dest..dest + (last - first));
                    }
                }
            }
        }
    }
}
