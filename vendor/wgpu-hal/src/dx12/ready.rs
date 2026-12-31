//! Artosia's one change to this crate: shaders compiled before the program ships.
//!
//! FXC compiles inside the program, on the thread that draws, for up to 17 seconds a shader. A
//! program that names a table here gets its bytecode for exactly the HLSL FXC would be handed, and
//! FXC is called only for what the table lacks.

use std::sync::OnceLock;

/// The HLSL, its entry point and its target (`ps_5_1`), to the bytecode FXC makes of them.
pub type Ready = fn(source: &str, entry_point: &str, target: &str) -> Option<&'static [u8]>;

static READY: OnceLock<Ready> = OnceLock::new();

/// Names the table, once, before the first device is made.
pub fn set_ready_shaders(table: Ready) {
    let _ = READY.set(table);
}

pub(super) fn find(source: &str, entry_point: &str, target: &str) -> Option<&'static [u8]> {
    READY.get().and_then(|table| table(source, entry_point, target))
}
