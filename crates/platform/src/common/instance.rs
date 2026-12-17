//! What every OS's single-instance guard shares.

/// 64-bit FNV-1a: stable across builds and Rust versions, unlike `DefaultHasher`, so two
/// featherplay builds agree on a home's key.
pub(crate) fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &b| {
        (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A second launch's request on Linux and macOS, through the instance socket: `show\n` for a
/// plain launch (what every release has sent), `find\n` for `--quick-search`, and
/// `join <code's number, 10 digits>\n` for a join link. The reader takes the first
/// `HEAD` bytes, then as many more as `tail` says.
#[cfg_attr(windows, allow(dead_code, reason = "the Unix instance sockets' frame"))]
pub(crate) mod request {
    use crate::common::session_end::Ask;

    /// How many bytes every request starts with.
    pub(crate) const HEAD: usize = 5;
    const SHOW: &[u8] = b"show\n";
    const FIND: &[u8] = b"find\n";
    const JOIN: &[u8] = b"join ";
    /// A join's number, zero-padded, and its newline.
    const JOIN_TAIL: usize = 11;

    /// The bytes a second launch writes for `what`.
    pub(crate) fn encode(what: Ask) -> Vec<u8> {
        match what {
            Ask::Show => SHOW.to_vec(),
            Ask::QuickSearch => FIND.to_vec(),
            Ask::Join(code) => format!("join {code:010}\n").into_bytes(),
        }
    }

    /// How many bytes follow a request's first [`HEAD`].
    pub(crate) fn tail(head: &[u8]) -> usize {
        if head == JOIN { JOIN_TAIL } else { 0 }
    }

    /// What a whole request asks for; None for anything that isn't one, which is left
    /// unanswered.
    pub(crate) fn decode(bytes: &[u8]) -> Option<Ask> {
        match bytes {
            SHOW => Some(Ask::Show),
            FIND => Some(Ask::QuickSearch),
            [head @ .., b'\n'] if head.len() == HEAD + JOIN_TAIL - 1 => {
                let digits = head.strip_prefix(JOIN)?;
                if !digits.iter().all(u8::is_ascii_digit) {
                    return None;
                }
                std::str::from_utf8(digits)
                    .ok()?
                    .parse()
                    .ok()
                    .map(Ask::Join)
            }
            _ => None,
        }
    }

    #[cfg(test)]
    mod tests {
        use proptest::prelude::*;

        use super::*;

        #[test]
        fn each_request_reads_back_and_a_plain_launch_is_what_every_release_sent() {
            assert_eq!(encode(Ask::Show), b"show\n");
            assert_eq!(encode(Ask::Join(42)), b"join 0000000042\n");
            for what in [
                Ask::Show,
                Ask::QuickSearch,
                Ask::Join(0),
                Ask::Join(u32::MAX),
            ] {
                let bytes = encode(what);
                assert_eq!(bytes.len(), HEAD + tail(&bytes[..HEAD]), "{what:?}");
                assert_eq!(decode(&bytes), Some(what));
            }
            for bad in [
                &b"shown"[..],
                b"join 4294967296\n",
                b"join +000000042\n",
                b"join 0000000042x",
                b"join 42\n",
            ] {
                assert_eq!(decode(bad), None, "{:?}", String::from_utf8_lossy(bad));
            }
        }

        proptest! {
            /// Any bytes read as a request without a panic, and only a request's own bytes
            /// read as one.
            #[test]
            fn only_a_requests_own_bytes_read_as_one(
                bytes in proptest::collection::vec(any::<u8>(), 0..24),
                near in "join [0-9+ -]{8,12}\n?",
            ) {
                for bytes in [bytes, near.into_bytes()] {
                    if let Some(what) = decode(&bytes) {
                        prop_assert_eq!(encode(what), bytes);
                    }
                }
            }

            /// Every join's number crosses whole.
            #[test]
            fn every_join_crosses_whole(code in any::<u32>()) {
                let bytes = encode(Ask::Join(code));
                prop_assert_eq!(tail(&bytes[..HEAD]), bytes.len() - HEAD);
                prop_assert_eq!(decode(&bytes), Some(Ask::Join(code)));
            }
        }
    }
}
