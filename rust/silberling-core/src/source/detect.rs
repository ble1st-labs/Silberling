//! Sector-level content checks on top of [SectorSource].

use super::{ReadError, SECTOR, SectorSource, is_scrambled_sector};

/// True when the sector at `lba` is delivered encrypted — without any key: a drive refuses it
/// ([ReadError::Scrambled], 6F/03), an ISO image delivers it with the PES scrambling bits set.
pub fn sector_scrambled(src: &mut dyn SectorSource, lba: u32) -> Result<bool, ReadError> {
    let mut sector = [0u8; SECTOR];
    match src.read(lba, 1, &mut sector) {
        Ok(()) => Ok(is_scrambled_sector(&sector)),
        Err(ReadError::Scrambled { .. }) => Ok(true),
        Err(e) => Err(e),
    }
}

/// True when the payload (after the always-clear header) contains MPEG start codes (00 00 01 xx).
pub fn payload_has_start_code(sector: &[u8]) -> bool {
    sector.len() == SECTOR && sector[0x80..].windows(3).any(|w| w == [0, 0, 1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::mem::MemSource;

    #[test]
    fn sector_scrambled_detects_bits_without_keys() {
        let mut data = vec![0u8; 2 * SECTOR];
        for (s, scrambled) in [(0usize, false), (1, true)] {
            let sec = &mut data[s * SECTOR..(s + 1) * SECTOR];
            sec[0..4].copy_from_slice(&[0, 0, 1, 0xBA]);
            if scrambled {
                sec[0x14] = 0x30;
            }
        }
        let mut mem = MemSource::new(data);
        assert!(!sector_scrambled(&mut mem, 0).unwrap());
        assert!(sector_scrambled(&mut mem, 1).unwrap());
    }
}
