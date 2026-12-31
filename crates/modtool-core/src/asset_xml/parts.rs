//! Reads a large list of `<ModOp>` on several processor cores.
//!
//! `collection.xml` holds more than 11,000 of them one after another. Each part of the text gets a
//! tree of its own, and the trees are joined to the one that a single pass gives.

use super::config::ParseOptions;
use super::error::XmlError;
use super::model::{ElementExtra, NONE, Span, Tree};
use super::parse::Parser;

/// Smallest part of the text that is worth a thread.
pub(super) const PART: usize = 2 << 20;
const ROOT: &str = "<ModOps>";
const ITEM: &str = "\n  <ModOp ";
/// Index of the root element in every tree.
const ROOT_INDEX: u32 = 1;

/// `None` when the text is short, has another form or is not in order; it is then read in one pass,
/// which also tells what is wrong.
pub(super) fn parse_in_parts(source: &str, options: &ParseOptions, part: usize) -> Option<Tree> {
    if !source.starts_with(ROOT) || source.len() < 2 * part {
        return None;
    }
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let part = part.max(source.len().div_ceil(cores));
    let mut starts = vec![0];
    while let Some(rest) = source.as_bytes().get(starts[starts.len() - 1] + part..)
        && let Some(found) = find(rest, ITEM.as_bytes())
    {
        // The line break and the indentation stay in the part before.
        starts.push(source.len() - rest.len() + found + ITEM.find('<')?);
    }
    let ends = starts[1..].iter().copied().chain([source.len()]);
    let parts: Vec<_> = starts.iter().copied().zip(ends).collect();
    let trees: Vec<Option<Tree>> = std::thread::scope(|scope| {
        let threads: Vec<_> = parts
            .iter()
            .map(|&(start, end)| scope.spawn(move || parse_part(source, start, end, options)))
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().ok().flatten())
            .collect()
    });
    let trees: Vec<Tree> = trees.into_iter().collect::<Option<_>>()?;
    let nodes: usize = trees.iter().map(|tree| tree.nodes.len()).sum();
    (nodes <= options.limits.max_nodes).then(|| join(trees))
}

fn find(text: &[u8], item: &[u8]) -> Option<usize> {
    memchr::memmem::find(text, item)
}

/// `None` unless the part is well-formed and only the last one closes the root.
fn parse_part(source: &str, start: usize, end: usize, options: &ParseOptions) -> Option<Tree> {
    let mut tree = Tree::new();
    let mut parser = Parser::new(&source[..end], &mut tree, options);
    if start > 0 {
        parser.enter_root(Span::new(0, ROOT.len()), Span::new(1, ROOT.len() - 1));
    }
    let read: Result<(), XmlError> = parser.read(start);
    read.ok()?;
    let open = parser.open_elements() == [ROOT_INDEX];
    if end == source.len() {
        parser.finish().ok()?;
    } else if !open {
        return None;
    }
    tree.diagnostics.is_empty().then_some(tree)
}

/// Every tree has the document and the root as its first two nodes.
fn join(trees: Vec<Tree>) -> Tree {
    let mut trees = trees.into_iter();
    let mut all = trees.next().unwrap_or_else(Tree::new);
    let rest = trees.as_slice();
    all.nodes
        .reserve_exact(rest.iter().map(|tree| tree.nodes.len()).sum());
    all.elements
        .reserve_exact(rest.iter().map(|tree| tree.elements.len()).sum());
    for tree in trees {
        let node_shift = all.nodes.len() as u32 - 2;
        let element_shift = all.elements.len() as u32 - 1;
        let node = |index: u32| match index {
            NONE | 0 | ROOT_INDEX => index,
            index => index + node_shift,
        };
        let (own_root, own_document) = (tree.nodes[1].clone(), tree.nodes[0].clone());
        let (root_last, document_last) = (all.nodes[1].last_child, all.nodes[0].last_child);
        all.nodes
            .extend(tree.nodes.into_iter().skip(2).map(|mut data| {
                for link in [
                    &mut data.parent,
                    &mut data.first_child,
                    &mut data.last_child,
                    &mut data.prev_sibling,
                    &mut data.next_sibling,
                ] {
                    *link = node(*link);
                }
                if data.element != NONE {
                    data.element += element_shift;
                }
                data
            }));
        let mut elements = tree.elements.into_iter();
        let closed: Option<ElementExtra> = elements.next();
        all.elements.extend(elements);
        // The children of the root go on behind those of the parts before.
        if own_root.first_child != NONE {
            let first = node(own_root.first_child);
            all.nodes[first as usize].prev_sibling = root_last;
            match root_last {
                NONE => all.nodes[1].first_child = first,
                last => all.nodes[last as usize].next_sibling = first,
            }
            all.nodes[1].last_child = node(own_root.last_child);
        }
        // What stands behind the root in the last part.
        all.nodes[1].next_sibling = node(own_root.next_sibling);
        debug_assert_eq!(document_last, ROOT_INDEX);
        all.nodes[0].last_child = node(own_document.last_child);
        all.nodes[1].form = own_root.form;
        if let Some(closed) = closed {
            all.elements[0].close_raw = closed.close_raw;
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asset_xml::Document;

    fn tree(document: &Document) -> Vec<String> {
        let nodes = document.tree.nodes.iter().map(|node| {
            let element = document.tree.elements.get(node.element as usize);
            format!(
                "{:?} {:?} {:?} {:?} {:?}",
                (node.kind, node.form, node.raw, node.element),
                (node.parent, node.first_child, node.last_child),
                (node.prev_sibling, node.next_sibling),
                element.map(|element| (element.name, element.close_raw)),
                element.map(|element| element.attrs.len()),
            )
        });
        nodes.collect()
    }

    fn list(items: usize, end: &str) -> String {
        let item = |number| {
            format!(
                "\n  <ModOp GUID=\"{number}\" Type='x'>\n    <A>ä{number}</A><B /><!-- c --></ModOp>"
            )
        };
        format!("<ModOps>{}{end}", (0..items).map(item).collect::<String>())
    }

    #[test]
    fn the_parts_give_the_same_tree_as_one_pass() {
        let options = ParseOptions::tolerant();
        for end in ["\n</ModOps>", "</ModOps>\n<!-- end -->\n", "</>"] {
            for items in [3, 40, 41] {
                let text = list(items, end);
                let mut document = Document::parse(&text).unwrap();
                let single = tree(&document);
                document.tree = parse_in_parts(&text, &options, 100).expect("in parts");
                assert_eq!(tree(&document), single, "{items} {end:?}");
            }
        }
    }

    #[test]
    fn anything_unusual_is_left_to_the_single_pass() {
        let options = ParseOptions::tolerant();
        let parts = |text: &str| parse_in_parts(text, &options, 100).is_some();
        assert!(!parts(&list(2, "</ModOps>").replace("ModOps", "Other")));
        assert!(!parts(&list(40, "")), "never closed");
        assert!(!parts(&list(40, "</ModOps></ModOps>")));
        let text = list(40, "\n</ModOps>");
        assert!(parts(&text));
        assert!(!parts(&text.replacen("</ModOp>", "", 1)));
        assert!(
            !parts(&text.replacen("</ModOp>", "<!--", 1)),
            "in a comment"
        );
        assert!(!parts(&text.replacen(
            "<B />",
            "</ModOp></ModOps><ModOps><ModOp>",
            1
        )));
    }

    /// Set `MODTOOL_SPEED_HOME` to the folder of a finished setup.
    #[test]
    #[ignore = "needs the files of an installed game"]
    fn speed_with_the_real_collection() {
        let home = std::env::var("MODTOOL_SPEED_HOME").unwrap();
        let text = std::fs::read_to_string(home + "/bin/collection.xml").unwrap();
        let options = ParseOptions::tolerant();
        let mut single = Tree::new();
        for _ in 0..3 {
            let start = std::time::Instant::now();
            single = Tree::new();
            let mut parser = Parser::new(&text, &mut single, &options);
            parser.read(0).unwrap();
            parser.finish().unwrap();
            println!("one pass {:.2?}", start.elapsed());
            let start = std::time::Instant::now();
            assert!(parse_in_parts(&text, &options, PART).is_some());
            println!("in parts {:.2?}", start.elapsed());
        }
        let mut document = Document::parse("<A/>").unwrap();
        document.tree = single;
        let single = tree(&document);
        document.tree = parse_in_parts(&text, &options, PART).unwrap();
        assert!(tree(&document) == single, "the trees differ");
        println!("{} nodes, the same", single.len());
    }
}
