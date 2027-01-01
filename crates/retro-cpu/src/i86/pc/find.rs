//! DOS FindFirst and FindNext over the verified files mounted by the driver.
use super::{AX, CARRY, File, Halt, Pc};

const ENTRY_SIZE: usize = 43;
const NO_MORE_FILES: u16 = 18;

pub(super) fn path(ram: &[u8], at: usize) -> Result<&[u8], Halt> {
    let path = ram.get(at..).ok_or(Halt::Crashed)?;
    let len = path
        .iter()
        .take(128)
        .position(|&b| b == 0)
        .ok_or(Halt::Crashed)?;
    Ok(&path[..len])
}

impl Pc {
    pub(super) fn find_first(&mut self, at: usize, flags: &mut u16) -> Result<(), Halt> {
        let path = path(&self.mem.ram, at)?;
        let name = path
            .rsplit(|&b| matches!(b, b'\\' | b'/' | b':'))
            .next()
            .ok_or(Halt::Crashed)?;
        if let Some(ext @ [_, ..]) = name.strip_prefix(b"*.")
            && ext.len() <= 3
        {
            let mut extension = [0; 3];
            extension[..ext.len()].copy_from_slice(ext);
            return self.find_extension(0, extension, flags);
        }
        let Some(file) = self.files.iter().find(|f| f.matches(path)) else {
            self.cpu.regs[AX] = 2;
            *flags |= CARRY;
            return Ok(());
        };
        write_entry(
            self.mem.edit(self.transfer_area.address(), ENTRY_SIZE)?,
            file,
        )?;
        self.mem.written(self.transfer_area.address(), ENTRY_SIZE);
        self.cpu.regs[AX] = 0;
        Ok(())
    }

    pub(super) fn find_next(&mut self, flags: &mut u16) -> Result<(), Halt> {
        // DOS keeps a cursor in the reserved bytes so callers can switch DTAs.
        let entry = self.mem.edit(self.transfer_area.address(), ENTRY_SIZE)?;
        let index = u16::from_le_bytes([entry[0], entry[1]]);
        let ext = [entry[2], entry[3], entry[4]];
        self.find_extension(usize::from(index), ext, flags)
    }

    fn find_extension(&mut self, from: usize, ext: [u8; 3], flags: &mut u16) -> Result<(), Halt> {
        let len = ext.iter().position(|&b| b == 0).unwrap_or(ext.len());
        let next = self.files.iter().enumerate().skip(from).find(|(_, f)| {
            // DOS *.* also includes names without an extension.
            &ext[..len] == b"*"
                || (len > 0
                    && f.name.split_once('.').is_some_and(|(_, suffix)| {
                        suffix.as_bytes().eq_ignore_ascii_case(&ext[..len])
                    }))
        });
        let Some((index, file)) = next else {
            self.cpu.regs[AX] = NO_MORE_FILES;
            *flags |= CARRY;
            return Ok(());
        };
        let cursor = u16::try_from(index + 1).map_err(|_| Halt::Crashed)?;
        let entry = self.mem.edit(self.transfer_area.address(), ENTRY_SIZE)?;
        write_entry(entry, file)?;
        entry[..2].copy_from_slice(&cursor.to_le_bytes());
        entry[2..5].copy_from_slice(&ext);
        self.mem.written(self.transfer_area.address(), ENTRY_SIZE);
        self.cpu.regs[AX] = 0;
        Ok(())
    }
}

fn write_entry(entry: &mut [u8], file: &File) -> Result<(), Halt> {
    entry.fill(0);
    entry[26..30].copy_from_slice(
        &u32::try_from(file.data.len())
            .map_err(|_| Halt::Crashed)?
            .to_le_bytes(),
    );
    entry[30..42]
        .get_mut(..file.name.len())
        .ok_or(Halt::Crashed)?
        .copy_from_slice(file.name.as_bytes());
    Ok(())
}
