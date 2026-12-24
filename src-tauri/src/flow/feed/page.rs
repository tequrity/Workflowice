//! The part of a chat one answer carries. The app's window takes it as it is; a client far away can set a limit in
//! bytes and fetch pictures separately.

use sha2::{Digest, Sha256};

use super::Item;

/// Items a page gets again from the end of what it has: a call's result lands on an item it already has.
const AGAIN: usize = 30;
/// Items a page gets at first; earlier ones on request (`all` or `before`).
const FIRST: usize = 400;
/// What a cut text ends with.
const CUT: &str = "…";

#[derive(Debug, Clone, Default)]
pub struct Ask {
    /// How many items, from the first, the client already has.
    pub have: usize,
    /// Everything from the first item (with a limit: as many of the last ones as fit).
    pub all: bool,
    /// Only items before this one, the nearest first to be kept: scrolling back.
    pub before: Option<usize>,
    /// The most the items may take as JSON. If newer items didn't fit, the client asks again with a larger `have`.
    pub max_bytes: Option<usize>,
    /// Pictures as references for [`image`] instead of their content.
    pub image_refs: bool,
}

/// Which items to send: the number of the first one, and the items.
pub fn page(items: &[Item], ask: &Ask) -> (usize, Vec<Item>) {
    let end = ask.before.unwrap_or(items.len()).min(items.len());
    let forward = ask.have > 0 && !ask.all && ask.before.is_none();
    let first = if forward {
        ask.have.min(end).saturating_sub(AGAIN)
    } else if ask.all {
        0
    } else {
        end.saturating_sub(FIRST)
    };
    let ready = |i: usize| {
        let mut it = items[i].clone();
        if ask.image_refs {
            refer(&mut it, i);
        }
        it
    };
    let Some(max) = ask.max_bytes else {
        return (first, (first..end).map(ready).collect());
    };
    // Around `from`: first the items after it, which the client doesn't have, or, scrolling back, only those before.
    let from = if forward { ask.have.min(end) } else { end };
    let mut left = max;
    let mut newer = vec![];
    for i in from..end {
        let mut it = ready(i);
        if newer.is_empty() {
            // One item always goes, or the client would never get further. Half stays for the items it gets again.
            shorten(&mut it, max / 2);
        }
        let n = size(&it);
        if n > left && !newer.is_empty() {
            break;
        }
        left = left.saturating_sub(n);
        newer.push(it);
        if newer.len() == 1 && first < from {
            // Leave room for the overlap before going on.
            let again: usize = (first..from).map(|i| size(&ready(i))).sum();
            left = left.saturating_sub(again.min(max / 2));
        }
    }
    let taken: usize = newer.iter().map(size).sum();
    let mut left = max.saturating_sub(taken);
    let mut older = vec![];
    for i in (first..from).rev() {
        let mut it = ready(i);
        if older.is_empty() && newer.is_empty() {
            shorten(&mut it, max);
        }
        let n = size(&it);
        if n > left && !(older.is_empty() && newer.is_empty()) {
            break;
        }
        left = left.saturating_sub(n);
        older.push(it);
    }
    let start = from - older.len();
    older.reverse();
    older.extend(newer);
    (start, older)
}

/// The item's size in the answer, with the comma after it.
fn size(it: &Item) -> usize {
    serde_json::to_string(it).map_or(0, |s| s.len()) + 1
}

/// Cut the longest texts of an item until it fits.
fn shorten(it: &mut Item, max: usize) {
    loop {
        let over = size(it).saturating_sub(max);
        if over == 0 {
            return;
        }
        let texts: Vec<&mut String> = match it {
            Item::Person { text, images, .. } => {
                // Pictures sent whole don't fit anyway.
                if images.iter().map(String::len).sum::<usize>() > max / 2 {
                    images.clear();
                    continue;
                }
                vec![text]
            }
            Item::Agent { text, .. } | Item::Thinking { text } => vec![text],
            Item::Action {
                detail,
                output,
                diff,
                ..
            } => [Some(detail), output.as_mut(), diff.as_mut()]
                .into_iter()
                .flatten()
                .collect(),
            Item::Note { .. } => return,
        };
        let Some(longest) = texts.into_iter().max_by_key(|t| t.len()) else {
            return;
        };
        if longest.len() <= 2 * CUT.len() {
            return;
        }
        // A few rounds: escaping makes JSON longer than the text, and another text may be the longest after a cut.
        let mut keep = (longest.len() - over.min(longest.len() / 2)).saturating_sub(CUT.len());
        while !longest.is_char_boundary(keep) {
            keep -= 1;
        }
        longest.truncate(keep);
        longest.push_str(CUT);
    }
}

fn digest(image: &str) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(image.as_bytes())[..12])
}

/// Replace pictures with references: the item's number, the picture's number in it, and its digest.
fn refer(it: &mut Item, i: usize) {
    if let Item::Person { images, .. } = it {
        for (n, img) in images.iter_mut().enumerate() {
            *img = format!("image:{i}:{n}:{}", digest(img));
        }
    }
}

/// The picture behind a reference, as a `data:` URL. `None` if the conversation no longer has it.
pub fn image<'a>(items: &'a [Item], reference: &str) -> Option<&'a str> {
    let mut parts = reference.strip_prefix("image:")?.split(':');
    let (i, n) = (
        parts.next()?.parse::<usize>().ok()?,
        parts.next()?.parse::<usize>().ok()?,
    );
    let wanted = parts.next()?;
    let Item::Person { images, .. } = items.get(i)? else {
        return None;
    };
    images
        .get(n)
        .filter(|img| digest(img) == wanted)
        .map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(text: &str) -> Item {
        Item::Agent {
            text: text.into(),
            at: None,
        }
    }

    fn chat(n: usize) -> Vec<Item> {
        (0..n).map(|i| agent(&format!("{i:04}"))).collect()
    }

    fn total(items: &[Item]) -> usize {
        serde_json::to_string(items).unwrap().len()
    }

    #[test]
    fn without_a_limit_a_page_gets_the_last_items_then_only_newer_ones() {
        let items = chat(500);
        let ask = |have, all| Ask {
            have,
            all,
            ..Ask::default()
        };
        assert_eq!(page(&items, &ask(0, false)), (100, items[100..].to_vec()));
        assert_eq!(page(&items, &ask(0, true)), (0, items.clone()));
        assert_eq!(page(&items, &ask(490, false)), (460, items[460..].to_vec()));
        assert_eq!(page(&items, &ask(9999, false)).0, 470);
        assert_eq!(page(&[], &ask(0, false)), (0, vec![]));
    }

    #[test]
    fn with_a_limit_the_first_page_is_the_end_and_scrolling_back_reaches_the_beginning() {
        let items = chat(100);
        let mut ask = Ask {
            max_bytes: Some(1000),
            ..Ask::default()
        };
        let (mut start, got) = page(&items, &ask);
        assert_eq!(got, items[start..]);
        assert!(start > 0 && total(&got) <= 1001);
        while start > 0 {
            ask.before = Some(start);
            let (s, got) = page(&items, &ask);
            assert!(s < start);
            assert_eq!(got, items[s..start]);
            start = s;
        }
    }

    #[test]
    fn with_a_limit_newer_items_arrive_in_several_answers_without_gaps() {
        let mut items = chat(200);
        items[60] = agent(&"довгий ".repeat(2000));
        let mut have = 40;
        for _ in 0..200 {
            let (start, got) = page(
                &items,
                &Ask {
                    have,
                    max_bytes: Some(2000),
                    ..Ask::default()
                },
            );
            assert!(start <= have, "no gap");
            assert!(total(&got) <= 2001, "{}", total(&got));
            assert!(start + got.len() > have || have == 200, "always further");
            have = start + got.len();
            if have == 200 {
                return;
            }
        }
        panic!("never got everything");
    }

    #[test]
    fn an_item_larger_than_the_limit_is_cut() {
        let long = "\"рядок\"\n".repeat(5000);
        let items = [
            Item::Action {
                id: "1".into(),
                tool: super::super::Tool::Edit,
                name: "Edit".into(),
                detail: "a.rs".into(),
                output: Some(long.clone()),
                diff: Some(long.clone()),
                failed: false,
                at: None,
            },
            Item::Person {
                text: long,
                at: None,
                images: vec![format!("data:image/png;base64,{}", "A".repeat(50_000))],
            },
        ];
        for it in &items {
            let ask = Ask {
                max_bytes: Some(4000),
                ..Ask::default()
            };
            let (_, got) = page(std::slice::from_ref(it), &ask);
            assert_eq!(got.len(), 1);
            assert!((2000..=4001).contains(&total(&got)), "{}", total(&got));
        }
    }

    #[test]
    fn pictures_are_fetched_separately_by_reference() {
        let png = "data:image/png;base64,iVBORw0KGgo=";
        let items = [
            agent("hi"),
            Item::Person {
                text: "look".into(),
                at: None,
                images: vec!["data:image/png;base64,AAAA".into(), png.into()],
            },
        ];
        let ask = Ask {
            image_refs: true,
            ..Ask::default()
        };
        let (_, got) = page(&items, &ask);
        let Item::Person { images, .. } = &got[1] else {
            panic!("{got:?}");
        };
        assert!(images.iter().all(|i| i.starts_with("image:1:")));
        assert_eq!(image(&items, &images[1]), Some(png));
        // Another conversation in its place, or a made-up reference.
        assert_eq!(image(&items[1..], &images[1]), None);
        for bad in [
            "",
            "image:",
            "image:1:1",
            "image:1:1:00",
            "image:0:0:00",
            "image:9:9:00",
            png,
        ] {
            assert_eq!(image(&items, bad), None, "{bad}");
        }
    }
}
