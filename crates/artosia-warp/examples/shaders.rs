//! Compiles the shaders Artosia ships (`tools/make-shaders.sh`): `shaders <folder>` adds the text of this
//! crate's own shaders to those the programs left in the folder, hands each to FXC as wgpu does, and
//! writes the bytecode and its table into `crates/artosia-warp/shaders`.

#[cfg(not(windows))]
fn main() {
    eprintln!("only Windows compiles shaders while the program runs");
}

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use std::path::{Path, PathBuf};
    let folder = PathBuf::from(std::env::args().nth(1).ok_or_else(|| std::io::Error::other("shaders <folder>"))?);
    // SAFETY: before any other thread starts.
    unsafe { std::env::set_var("ARTOSIA_KEEP_SHADERS", &folder) };
    artosia_warp::shaders::install();
    let gpu = rune::render::Gpu::headless();
    artosia_warp::shaders::make_every(&gpu.device, &gpu.queue);
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("shaders");
    let mut names = Vec::new();
    for file in std::fs::read_dir(&folder)? {
        let file = file?.file_name().to_string_lossy().into_owned();
        let [name, entry, target, "hlsl"] = file.split('.').collect::<Vec<_>>()[..] else { continue };
        let source = std::fs::read_to_string(folder.join(&file))?;
        assert_eq!(name, artosia_warp::shaders::name(&source, entry, target), "{file} was changed");
        let from = std::time::Instant::now();
        let bytecode = fxc(&source, entry, target)?;
        println!("{name} {entry} {target}: {} KB in {:.1} s", bytecode.len() / 1024, from.elapsed().as_secs_f32());
        std::fs::write(out.join(format!("{name}.dxbc")), bytecode)?;
        names.push(name.to_string());
    }
    for file in std::fs::read_dir(&out)? {
        let path = file?.path();
        if path.extension().is_some_and(|kind| kind == "dxbc") {
            names.extend(path.file_stem().map(|name| name.to_string_lossy().into_owned()));
        }
    }
    names.sort();
    names.dedup();
    let rows: String = names.iter().map(|name| format!("    (\"{name}\", include_bytes!(\"{name}.dxbc\")),\n")).collect();
    std::fs::write(out.join("table.rs"), format!("// Written by tools/make-shaders.sh.\nstatic TABLE: &[(&str, &[u8])] = &[\n{rows}];\n"))
}

#[cfg(windows)]
#[link(name = "d3dcompiler")]
unsafe extern "system" {
    fn D3DCompile(source: *const u8, len: usize, name: *const i8, defines: *const u8, include: *mut u8, entry: *const i8, target: *const i8, flags1: u32, flags2: u32, code: *mut *mut Blob, errors: *mut *mut Blob) -> i32;
}

#[cfg(windows)]
#[repr(C)]
struct Blob {
    vtbl: *const BlobVtbl,
}

#[cfg(windows)]
#[repr(C)]
struct BlobVtbl {
    _query_interface: usize,
    _add_ref: usize,
    release: unsafe extern "system" fn(*mut Blob) -> u32,
    pointer: unsafe extern "system" fn(*mut Blob) -> *const u8,
    size: unsafe extern "system" fn(*mut Blob) -> usize,
}

/// FXC as wgpu calls it: strictness only.
#[cfg(windows)]
fn fxc(source: &str, entry: &str, target: &str) -> std::io::Result<Vec<u8>> {
    const STRICTNESS: u32 = 1 << 11;
    let (entry, target) = (std::ffi::CString::new(entry)?, std::ffi::CString::new(target)?);
    let (mut code, mut errors) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: D3DCompile reads `source` and fills two COM blobs, each read and released once.
    unsafe {
        let result = D3DCompile(source.as_ptr(), source.len(), std::ptr::null(), std::ptr::null(), std::ptr::null_mut(), entry.as_ptr(), target.as_ptr(), STRICTNESS, 0, &mut code, &mut errors);
        let read = |blob: *mut Blob| {
            let bytes = std::slice::from_raw_parts(((*(*blob).vtbl).pointer)(blob), ((*(*blob).vtbl).size)(blob)).to_vec();
            ((*(*blob).vtbl).release)(blob);
            bytes
        };
        if result < 0 {
            return Err(std::io::Error::other(format!("FXC failed ({result:#x}): {}", String::from_utf8_lossy(&read(errors)))));
        }
        if !errors.is_null() {
            read(errors);
        }
        Ok(read(code))
    }
}
