//! The seconds of a start, step by step, in `Temp/start-times.log` of the
//! program folder: where a slow start loses its time on this computer.

use std::path::Path;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();
static STEPS: Mutex<Vec<(f32, String)>> = Mutex::new(Vec::new());

/// Notes that the start has reached `step`.
pub fn mark(step: &str) {
    let seconds = START.get_or_init(Instant::now).elapsed().as_secs_f32();
    let mut steps = STEPS.lock().unwrap_or_else(PoisonError::into_inner);
    // Only the start is of interest, not the hours after it.
    if steps.len() < 400 {
        steps.push((seconds, step.to_owned()));
    }
}

/// Writes the steps so far; a later call writes them again with the new ones.
pub fn write(home: &Path) {
    let steps = STEPS.lock().unwrap_or_else(PoisonError::into_inner);
    let mut text = String::from("seconds  since the step before  step\r\n");
    let mut before = 0.0;
    for (seconds, step) in steps.iter() {
        text.push_str(&format!(
            "{seconds:7.2}  {:7.2}  {step}\r\n",
            seconds - before
        ));
        before = *seconds;
    }
    let _ = std::fs::write(home.join("Temp").join("start-times.log"), text);
}
