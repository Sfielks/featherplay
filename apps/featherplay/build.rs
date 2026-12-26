#![allow(
    clippy::print_stdout,
    reason = "Cargo consumes build directives on stdout"
)]
//! Embed translations and package the application icons and manifest.
use std::path::Path;
mod rune_i18n;

/// Icon sizes and the drawing each one is rendered from: the 16 and 24 px drawings are
/// tuned for their size; 20 px uses the 24 px drawing, 32 px and up the master.
const SIZES: [(u32, &str); 6] = [
    (16, "-16"),
    (20, "-24"),
    (24, "-24"),
    (32, ""),
    (48, ""),
    (256, ""),
];

/// featherplay runs as the user, on Windows 10 and 11 (the one `supportedOS`), and uses the
/// segment heap to keep less free memory committed after allocations are released. Rune sets
/// the process DPI awareness at startup.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="candygoogy.featherplay" version="{version}.0" processorArchitecture="*"/>
  <description>featherplay</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings xmlns:ws2020="http://schemas.microsoft.com/SMI/2020/WindowsSettings">
      <ws2020:heapType>SegmentHeap</ws2020:heapType>
    </windowsSettings>
  </application>
</assembly>
"#;

/// What Windows shows of the exe, in its properties and in Task Manager. The setup's own are
/// in `packaging/windows/featherplay.iss`, whose script checks that a built exe has these.
const DETAILS: &str = r#"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "candygoogy"
      VALUE "FileDescription", "featherplay"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "featherplay"
      VALUE "LegalCopyright", "Copyright (c) candygoogy. MIT licence."
      VALUE "OriginalFilename", "featherplay.exe"
      VALUE "ProductName", "featherplay"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#;

/// The Linux icon's sizes (the hicolor theme's usual ones), drawn the same way: 22 px from
/// the 24 px drawing.
const LINUX_SIZES: [(u32, &str); 9] = [
    (16, "-16"),
    (22, "-24"),
    (24, "-24"),
    (32, ""),
    (48, ""),
    (64, ""),
    (128, ""),
    (256, ""),
    (512, ""),
];

fn main() {
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    rune_i18n::build();
    println!("cargo:rerun-if-changed=ui/logo");
    std::fs::write(Path::new(&out).join("mark.rs"), mark()).expect("write mark.rs");
    let ico = Path::new(&out).join("featherplay.ico");
    std::fs::write(&ico, icon("tri-vane")).expect("write icon");
    let light = Path::new(&out).join("featherplay-light.ico");
    std::fs::write(&light, icon("tri-vane-light")).expect("write light icon");
    let target = |key: &str| std::env::var(key).unwrap_or_default();
    if target("CARGO_CFG_TARGET_OS") == "windows" && target("PROFILE") == "release" {
        // The installer's wizard images (packaging/windows/featherplay.iss): the small one for
        // the top corner, and the logo centred on a clear 164:314 panel for the finish page
        // (the size Inno recommends for 200 % scaling). The light logo for Windows' light mode,
        // the dark one for dark mode, as for the taskbar.
        for (name, svg) in [("", "tri-vane"), ("-light", "tri-vane-light")] {
            let master = Path::new("ui/logo").join(format!("{svg}.svg"));
            let small = Path::new(&out).join(format!("installer-small{name}.png"));
            std::fs::write(&small, render(&master, 256)).expect("write installer-small.png");
            let panel = Path::new(&out).join(format!("installer-panel{name}.png"));
            std::fs::write(&panel, render_on(&master, (430, 824), 192))
                .expect("write installer-panel.png");
        }
    }

    // Linux: the icon at the freedesktop sizes, `hicolor/<size>.png`, which
    // packaging/linux/build-linux.sh installs into share/icons/hicolor beside the SVG.
    if target("CARGO_CFG_TARGET_OS") == "linux" {
        let dir = Path::new(&out).join("hicolor");
        std::fs::create_dir_all(&dir).expect("create hicolor");
        for (size, drawing) in LINUX_SIZES {
            let svg = format!("ui/logo/tri-vane{drawing}.svg");
            std::fs::write(
                dir.join(format!("{size}.png")),
                render(Path::new(&svg), size),
            )
            .expect("write a hicolor icon");
        }
    }

    // Have Windows take the libraries the exe is linked to from System32 alone
    // (LOAD_LIBRARY_SEARCH_SYSTEM32). By default it looks in the exe's own folder first: for
    // the portable exe often Downloads, where a file with a library's name may lie.
    // `load_from_system_only` does the same for the ones loaded later.
    if target("CARGO_CFG_TARGET_ENV") == "msvc" {
        println!("cargo:rustc-check-cfg=cfg(unoptimized_debug)");
        // Opening a shared native window exhausts the 1 MiB main stack without optimisation.
        if target("PROFILE") == "debug" && target("OPT_LEVEL") == "0" {
            println!("cargo:rustc-cfg=unoptimized_debug");
            println!("cargo:rustc-link-arg-bins=/STACK:4194304");
        }
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
        // secur32 (TLS by schannel) only passes calls on to sspicli.dll, which Windows looks
        // up without that flag. Loaded at its first use, it comes after `main` has set the
        // search for the whole process.
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:secur32.dll");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }

    // Release: fold identical functions into one. rustc passes /OPT:REF,NOICF to link.exe
    // by default on MSVC, so /OPT:ICF turns ICF back on; Linux x86_64 uses rust-lld
    // (0.3 MB less, 2026-11-13), whereas aarch64 links with the system's ld, which has no
    // `--icf`.
    if target("CARGO_CFG_TARGET_ENV") == "msvc" && target("PROFILE") == "release" {
        println!("cargo:rustc-link-arg-bins=/OPT:ICF");
    }
    if target("CARGO_CFG_TARGET_OS") == "linux"
        && target("CARGO_CFG_TARGET_ARCH") == "x86_64"
        && target("PROFILE") == "release"
    {
        println!("cargo:rustc-link-arg-bins=-Wl,--icf=all");
    }

    // Resource ID 1 is the first icon group, the one Explorer and the shell pick; type 24 ID 1
    // is the exe's manifest, which Windows reads as the process starts.
    let version = env!("CARGO_PKG_VERSION");
    let numbers = version.replace('.', ",");
    let rc = Path::new(&out).join("featherplay.rc");
    let manifest = Path::new(&out).join("featherplay.manifest");
    std::fs::write(&manifest, MANIFEST.replace("{version}", version)).expect("write manifest");
    let path = |p: &Path| p.display().to_string().replace('\\', "/");
    let (ico_path, manifest_path) = (path(&ico), path(&manifest));
    std::fs::write(
        &rc,
        format!("1 ICON \"{ico_path}\"\n1 24 \"{manifest_path}\"\n")
            + &DETAILS
                .replace("{version}", version)
                .replace("{numbers}", &numbers),
    )
    .expect("write rc");
    embed_resource::compile_for(&rc, ["featherplay"], embed_resource::NONE)
        .manifest_optional()
        .expect("compile the icon, manifest and version resources");
}

/// The mark for `ui/icons.rs`: each shape of the drawing as a glyph of one colour, and the colour.
fn mark() -> String {
    let svg = std::fs::read_to_string("ui/logo/tri-vane.svg").expect("read the mark");
    let drawing = resvg::usvg::roxmltree::Document::parse(&svg).expect("parse the mark");
    let shapes = drawing.root_element().children().filter(|n| n.is_element());
    let parts: Vec<String> = shapes
        .map(|shape| {
            let of = |name| shape.attribute(name).expect("a shape of the mark");
            assert_eq!(shape.tag_name().name(), "path");
            let body = format!("<path fill=\"currentColor\" d=\"{}\"/>", of("d"));
            let colour = of("fill").replace('#', "0x");
            let name = format!("featherplay-mark-{}", of("id"));
            format!("(rune::Icon {{ name: {name:?}, view: 64.0, body: {body:?} }}, {colour}),\n")
        })
        .collect();
    format!(
        "static MARK: [(rune::Icon, u32); {}] = [\n{}];\n",
        parts.len(),
        parts.concat()
    )
}

/// An ICO with one PNG entry per size (Vista and later read PNG entries at every size),
/// rendered from `ui/logo/<name>{,-24,-16}.svg`.
fn icon(name: &str) -> Vec<u8> {
    let pngs: Vec<(u32, Vec<u8>)> = SIZES
        .iter()
        .map(|&(size, drawing)| {
            let svg = format!("ui/logo/{name}{drawing}.svg");
            (size, render(Path::new(&svg), size))
        })
        .collect();
    let mut ico = Vec::new();
    ico.extend_from_slice(&[0, 0, 1, 0]);
    ico.extend_from_slice(&(pngs.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * pngs.len() as u32;
    for (size, png) in &pngs {
        // 256 is stored as 0.
        let dim = if *size >= 256 { 0 } else { *size as u8 };
        ico.extend_from_slice(&[dim, dim, 0, 0]);
        ico.extend_from_slice(&1u16.to_le_bytes()); // colour planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in &pngs {
        ico.extend_from_slice(png);
    }
    ico
}

fn render(svg: &Path, size: u32) -> Vec<u8> {
    render_on(svg, (size, size), size)
}

/// The drawing `size` px wide, centred on a transparent canvas.
fn render_on(svg: &Path, (width, height): (u32, u32), size: u32) -> Vec<u8> {
    let data = std::fs::read(svg).unwrap_or_else(|e| panic!("read {}: {e}", svg.display()));
    let tree = resvg::usvg::Tree::from_data(&data, &resvg::usvg::Options::default())
        .unwrap_or_else(|e| panic!("parse {}: {e}", svg.display()));
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height).expect("pixmap");
    let scale = size as f32 / tree.size().width();
    let x = (width as f32 - tree.size().width() * scale) / 2.0;
    let y = (height as f32 - tree.size().height() * scale) / 2.0;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, x, y),
        &mut pixmap.as_mut(),
    );
    pixmap.encode_png().expect("encode png")
}
