//! Rig scripts borrow their words from one input buffer. Bound the number of
//! expanded instructions, including nested repeats, before copying any block.

const LIMIT: usize = 65_536;

#[derive(Clone, Copy, Debug)]
pub(super) struct Step<'a> {
    pub line: usize,
    pub name: &'a str,
    pub arg: &'a str,
}

impl Step<'_> {
    pub fn index(self) -> Result<usize, String> {
        self.arg
            .parse()
            .map_err(|_| format!("line {}: expected a nonnegative index", self.line))
    }
}

pub(super) fn parse(text: &str) -> Result<Vec<Step<'_>>, String> {
    let mut steps = Vec::new();
    let mut blocks = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = n + 1;
        let command = raw.split('#').next().unwrap_or_default().trim();
        if command.is_empty() {
            continue;
        }
        let (name, rest) = command
            .split_once(char::is_whitespace)
            .unwrap_or((command, ""));
        let arg = rest.trim();
        match name {
            "repeat" => {
                let count = arg
                    .parse::<usize>()
                    .map_err(|_| format!("line {line}: repeat takes a count"))?;
                blocks.push((steps.len(), count, line));
            }
            "end" => {
                if !arg.is_empty() {
                    return Err(format!("line {line}: end takes no argument"));
                }
                let (start, count, _) = blocks
                    .pop()
                    .ok_or_else(|| format!("line {line}: end without repeat"))?;
                let end = steps.len();
                if count == 0 {
                    steps.truncate(start);
                } else if end > start {
                    if count > (LIMIT - start) / (end - start) {
                        return Err(format!("line {line}: too many steps"));
                    }
                    for _ in 1..count {
                        steps.extend_from_within(start..end);
                    }
                }
            }
            _ if steps.len() == LIMIT => return Err(format!("line {line}: too many steps")),
            _ => steps.push(Step { line, name, arg }),
        }
    }
    if let Some((_, _, line)) = blocks.pop() {
        return Err(format!("line {line}: repeat without end"));
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_scripts_preserve_card_order_search_text_and_update_retries() {
        let tour = parse(include_str!("../../../../scripts/rig/desktop/tour.txt")).unwrap();
        assert_eq!(tour[0].arg, "");
        assert_eq!(
            tour.iter()
                .filter(|s| s.name == "open-card")
                .map(|s| s.index().unwrap())
                .collect::<Vec<_>>(),
            [3, 0]
        );
        assert_eq!(
            tour.iter().find(|s| s.name == "search").unwrap().arg,
            "米津玄師 봄날 月亮代表我的心 أنا لحبيبي 🔥🎵✨"
        );
        let play = parse(include_str!("../../../../scripts/rig/appimage/play.txt")).unwrap();
        assert_eq!((play[1].name, play[1].index().unwrap()), ("library", 0));
        let update = parse(include_str!("../../../../scripts/rig/appimage/update.txt")).unwrap();
        assert_eq!(update.len(), 3 + 120 * 2);
        assert!(
            update[3..]
                .as_chunks::<2>()
                .0
                .iter()
                .all(|[wait, restart]| wait.name == "wait" && restart.arg == "Restart to update")
        );
    }

    #[test]
    fn nested_repeats_match_literal_sequences_including_empty_blocks() {
        for outer in 0..8 {
            for inner in 0..8 {
                let script = format!(
                    "startup\nrepeat {outer}\nback\nrepeat {inner}\nwait 50 # settle\nend\nend\nquit"
                );
                let actual = parse(&script).unwrap();
                let expected = ["startup"]
                    .into_iter()
                    .chain((0..outer).flat_map(|_| {
                        std::iter::once("back").chain(std::iter::repeat_n("wait", inner))
                    }))
                    .chain(["quit"])
                    .collect::<Vec<_>>();
                assert_eq!(actual.iter().map(|s| s.name).collect::<Vec<_>>(), expected);
            }
        }
    }

    #[test]
    fn invalid_or_excessive_repeats_fail_before_dispatch() {
        for input in [
            "end",
            "repeat 2",
            "repeat -1\nend",
            "repeat 1024\nrepeat 1024\nquit\nend\nend",
        ] {
            assert!(parse(input).is_err());
        }
    }
}
