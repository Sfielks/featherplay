//! What a Wayland compositor offers, asked on a connection of its own that ends with the
//! answer. The app's windows have theirs, which only the windowing library can read.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

/// Whether surfaces can be hung on an edge of the screen, as panels are.
pub fn layer_shell() -> io::Result<bool> {
    let name = std::env::var_os("WAYLAND_DISPLAY").filter(|v| !v.is_empty());
    // An absolute name stays as it is.
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default();
    let path = PathBuf::from(runtime).join(name.unwrap_or("wayland-0".into()));
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    offers(&mut stream, b"zwlr_layer_shell_v1\0")
}

/// Whether this interface is among the globals. A message is its object, its length and
/// opcode, and its arguments, in the machine's own byte order.
fn offers(stream: &mut (impl Read + Write), interface: &[u8]) -> io::Result<bool> {
    const DISPLAY: u32 = 1;
    const REGISTRY: u32 = 2;
    const DONE: u32 = 3;
    // `wl_display.get_registry`, then `wl_display.sync`, which is answered after it.
    let asks = [DISPLAY, 12 << 16 | 1, REGISTRY, DISPLAY, 12 << 16, DONE];
    stream.write_all(&asks.map(u32::to_ne_bytes).concat())?;
    loop {
        let mut head = [0; 8];
        stream.read_exact(&mut head)?;
        let [object, word] = [0, 4]
            .map(|at| u32::from_ne_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]));
        let mut body = vec![0; ((word >> 16) as usize).saturating_sub(head.len())];
        stream.read_exact(&mut body)?;
        match (object, word & 0xffff) {
            // Its number and the length of its name come first.
            (REGISTRY, 0)
                if body
                    .get(8..)
                    .is_some_and(|name| name.starts_with(interface)) =>
            {
                return Ok(true);
            }
            (DONE, _) => return Ok(false),
            (DISPLAY, 0) => return Err(io::Error::other("the compositor refused")),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(object: u32, opcode: u32, body: &[u8]) -> Vec<u8> {
        let word = ((body.len() as u32 + 8) << 16) | opcode;
        [&object.to_ne_bytes()[..], &word.to_ne_bytes(), body].concat()
    }

    fn global(number: u32, name: &str) -> Vec<u8> {
        let mut body = [number, name.len() as u32 + 1]
            .map(u32::to_ne_bytes)
            .concat();
        body.extend(name.bytes());
        body.resize((body.len() + 1).next_multiple_of(4), 0);
        body.extend(4u32.to_ne_bytes());
        message(2, 0, &body)
    }

    #[test]
    fn a_compositor_is_asked_for_its_layer_shell() {
        let done = message(3, 0, &[0; 4]);
        let ask = |answer: Vec<u8>| {
            let (mut ours, mut theirs) = UnixStream::pair().unwrap();
            theirs.write_all(&answer).unwrap();
            theirs.shutdown(std::net::Shutdown::Write).unwrap();
            offers(&mut ours, b"zwlr_layer_shell_v1\0")
        };
        let [plain, shell] = ["wl_compositor", "zwlr_layer_shell_v1"].map(|n| global(7, n));
        assert!(ask([&plain[..], &shell, &done].concat()).unwrap());
        // GNOME's has none, and a longer name is another thing.
        let other = global(8, "zwlr_layer_shell_v10");
        assert!(!ask([&plain[..], &other, &done].concat()).unwrap());
        // It went away, or refused.
        assert!(ask(plain).is_err());
        assert!(ask(message(1, 0, &[0; 12])).is_err());
    }
}
