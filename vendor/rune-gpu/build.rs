//! Deflates the two large archives of precompiled Direct3D 12 shaders, each shader by itself.
//! See VENDORED.md, "The changes".

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    for name in ["uber_dx12", "effects_dx12"] {
        let from = format!("src/shaders/{name}.dxbc");
        println!("cargo:rerun-if-changed={from}");
        let archive = std::fs::read(&from).unwrap_or_else(|e| panic!("read {from}: {e}"));
        let mut list = String::from("&[\n");
        let mut at = 0;
        while at < archive.len() {
            // A DXBC container says its own length, after its name, checksum and version.
            assert_eq!(&archive[at..at + 4], b"DXBC", "{from} at {at}");
            let len = archive[at + 24..at + 28].try_into().map(u32::from_le_bytes);
            let end = at + len.expect("four bytes") as usize;
            let mut deflated =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
            deflated.write_all(&archive[at..end]).expect("deflate");
            let file = format!("{name}-{at}.deflate");
            let bytes = deflated.finish().expect("deflate");
            std::fs::write(Path::new(&out).join(&file), bytes).expect("write a shader");
            let _ = writeln!(
                list,
                "({at}, include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{file}\"))),"
            );
            at = end;
        }
        list.push(']');
        std::fs::write(Path::new(&out).join(format!("{name}.rs")), list).expect("write the list");
    }
}
