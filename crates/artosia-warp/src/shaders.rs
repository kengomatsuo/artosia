//! Shaders ship compiled. On Windows wgpu hands every shader to FXC while the program runs, and the one
//! that draws six of the live backgrounds took it 17 seconds, on the thread that draws. The bytecode is
//! made on the build PC (`tools/make-shaders.sh`) and found here by the exact text FXC would be handed, so
//! it is what FXC would have made. macOS and Linux have no such step.
//!
//! After a change to a shader, or to Rune or wgpu, run the tool again; a test fails until then.

/// Uses the shipped bytecode in this program. First in `main`, before a window opens.
///
/// `ARTOSIA_KEEP_SHADERS=<folder>` writes there the text of each shader that was not shipped.
pub fn install() {
    #[cfg(windows)]
    wgpu::hal::dx12::set_ready_shaders(ready);
}

#[cfg(windows)]
include!("../shaders/table.rs");

/// The name of a shader in the table: its target, its entry point and its text.
pub fn name(source: &str, entry_point: &str, target: &str) -> String {
    blake3::hash(format!("{target}\0{entry_point}\0{source}").as_bytes()).to_hex()[..32].to_string()
}

#[cfg(windows)]
fn ready(source: &str, entry_point: &str, target: &str) -> Option<&'static [u8]> {
    let name = name(source, entry_point, target);
    let found = TABLE.binary_search_by(|(known, _)| (*known).cmp(name.as_str())).ok().map(|at| TABLE[at].1);
    if found.is_none() {
        MISSED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(format!("{entry_point} {target}"));
        if let Some(folder) = std::env::var_os("ARTOSIA_KEEP_SHADERS") {
            let file = std::path::Path::new(&folder).join(format!("{name}.{entry_point}.{target}.hlsl"));
            if let Err(error) = std::fs::write(&file, source) {
                eprintln!("artosia: {}: {error}", file.display());
            }
        }
    }
    found
}

#[cfg(windows)]
static MISSED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// The shaders this program had to compile itself.
#[cfg(windows)]
pub fn missed() -> Vec<String> {
    MISSED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
}

/// Makes every pipeline of this crate, for the tool and the test.
#[doc(hidden)]
pub fn make_every(device: &wgpu::Device, queue: &wgpu::Queue) {
    let format = wgpu::TextureFormat::Bgra8UnormSrgb;
    crate::live::make_every(device, queue, format);
    crate::video::Painter::new(device).make(device, format);
    crate::compositor::make(device, format);
}

#[cfg(all(test, windows))]
#[allow(clippy::expect_used)]
mod tests {
    #[test]
    fn no_shader_of_ours_is_compiled_while_the_program_runs() {
        super::install();
        let mut options = wgpu::InstanceDescriptor::new_without_display_handle();
        options.backends = wgpu::Backends::DX12;
        // As Rune makes it: without wgpu's own check of indirect draws, which Artosia has none of.
        options.flags.remove(wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL);
        options.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::Fxc;
        // Every graphics chip of this computer and Windows' own software one: a church's is another.
        let adapters = pollster::block_on(wgpu::Instance::new(options).enumerate_adapters(wgpu::Backends::DX12));
        assert!(!adapters.is_empty());
        for adapter in adapters {
            println!("{}", adapter.get_info().name);
            let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("a device");
            super::make_every(&device, &queue);
        }
        assert_eq!(super::missed(), Vec::<String>::new(), "run tools/make-shaders.sh");
    }
}
