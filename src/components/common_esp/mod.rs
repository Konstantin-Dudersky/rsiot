use std::time::Duration;

use esp_idf_svc::hal::delay::TickType;

pub fn duration_to_ticks(dur: Duration) -> u32 {
    let millis = dur.as_millis() as u64;
    let tick = TickType::new_millis(millis);
    tick.ticks()
}
