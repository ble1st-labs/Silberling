use std::sync::{Arc, Mutex, OnceLock};

pub trait SectorDecoder: Send + Sync {
    fn probe(&self, source: &mut dyn crate::source::SectorSource) -> bool;
    fn decode(&self, lba: u32, sectors: &mut [u8]);
}

fn cell() -> &'static Mutex<Option<Arc<dyn SectorDecoder>>> {
    static CELL: OnceLock<Mutex<Option<Arc<dyn SectorDecoder>>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

pub fn set(decoder: Option<Arc<dyn SectorDecoder>>) {
    *cell().lock().unwrap_or_else(|p| p.into_inner()) = decoder;
}

pub fn get() -> Option<Arc<dyn SectorDecoder>> {
    cell().lock().unwrap_or_else(|p| p.into_inner()).clone()
}
