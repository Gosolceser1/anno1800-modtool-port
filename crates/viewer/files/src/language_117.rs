//! In which language Anno 117 has its texts and its speech: the names of its languages, and the file and the folder of
//! each. PROVEN;
//! docs/anno117/engine/data-loading-speed.md, "Text and audio language, and missing texts".
//!
//! What a player picks is a number (`TextLanguage`, 0x142deb7e0) in the file of their account:
//! `account_117`. Without one the game takes the first language that the player may have
//! (0x142dec880): the first of all, where all are there.
//!
//! A text that the file of a language does not have is looked for in a second list (0x143006000), and "missing." is said
//! only when it is not there either. What fills that list is UNKNOWN: the file of the English texts is opened by
//! 0x14fd082d0 only where a language has no file at all. So `missing` is None here.
use crate::account_117::Account;
use crate::catalogue::sources;
use crate::cfg::Node;
use crate::game::Game;
use crate::language::{Languages, around, names, target};
use crate::plans::memmem;
use crate::program::Program;

/// `if id > last: no name`; `rax = id`; `lea rdx, [table]`; `mov rdx, [rdx+rax*8]`
const TABLE: (u64, &str) =
    (0x1_427B_DAB3, "66 83 fa ?? 77 46 48 0f bf c2 48 8d 15 ?? ?? ?? ?? 48 8b 14 c2");
/// `lea rax, [table]`; `mov r8, [rax+r8*8]`; `lea rdx, [data/base/config/gui/texts_%hs.xml]`; `lea rcx, [rbp-19h]`
const FORM: (u64, &str) =
    (0x1_4FD0_832C, "48 8d 05 ?? ?? ?? ?? 4e 8b 04 c0 48 8d 15 ?? ?? ?? ?? 48 8d 4d e7");
/// `mov edx, the asset of the languages`; `mov rax, [rcx]`; `vzeroupper`; `call [rax+18h]`; in what picks the speech
const ASSET: (u64, &str) =
    (0x1_42DE_CABD, "ba ?? ?? ?? ?? 48 8b 01 c5 f8 77 ff 50 18 48 85 c0 74 0d 48 8b c8 e8");
/// Where the languages are in the values of that asset, and in those of its template and the usual ones.
const LANGUAGES: [&str; 2] = ["languageconfig", "languages"];
/// Whose speech one has.
const KIND: &str = "audiolanguagetype";

pub(crate) fn read(program: &Program) -> Option<Languages> {
    let (at, code) = program.located(TABLE.0, TABLE.1)?;
    let table = target(at, &code, 17)?;
    let last = code[3];
    let (at, code) = program.located(FORM.0, FORM.1)?;
    // Both have to go by the same names.
    target(at, &code, 7).filter(|own| *own == table)?;
    let file = around(&program.wide_text(target(at, &code, 18)?)?, "%hs")?;
    let names = names(program, table, last)?;
    // Its numbers are for these names, one each.
    let account = Account::read(program).filter(|own| own.languages() == names.len());
    Some(Languages { names, file, missing: None, setting: None, account, speech: None })
}

fn down<'a>(node: &'a Node, path: &[&str]) -> Option<&'a Node> {
    path.iter().try_fold(node, |node, name| node.child(name))
}

/// The first node in *node* for which *found* gives something, with what it gives.
fn first<'a>(node: &'a Node, found: &impl Fn(&'a Node) -> Option<&'a Node>) -> Option<&'a Node> {
    found(node).or_else(|| node.children.iter().find_map(|own| first(own, found)))
}

/// The whole asset with that number in the *text* of assets.xml.
fn asset(text: &[u8], number: i32) -> Option<Node> {
    let at = memmem(text, format!("<GUID>{number}</GUID>").as_bytes())?;
    let tag = b"<Asset>";
    let start = text[..at].windows(tag.len()).rposition(|own| own == tag)?;
    let end = b"</Asset>";
    let end = at + memmem(&text[at..], end)? + end.len();
    let read = Node::read(&String::from_utf8_lossy(&text[start..end]));
    read.child("asset").cloned().or(Some(read))
}

/// The folder of the speech in the language *picked*, by its name: that which the game's list gives for it, which for
/// a language without a speech of its own is that of another. So the game hands it to its sounds, with no question whose
/// speech it is (0x142ffa600: `AudioLanguage` of that entry, 0x142ffa69b; confirmed 2026-12-27). It takes the
/// language that a script fixes (0x142ffa675), else that of the speech (0x142ffa67f), never that of the texts; one
/// that cannot be had is mended at the start in the way below (0x142f798e1 to 0x142f79902): `Languages::speech`.
///
/// When nothing is picked, or the folder is not there: that of the first language that has a speech of its own which is
/// there (0x142deca60: its `AudioLanguageType` is itself, 0x142decb15, and its archive is there, 0x142deccbb).
/// *assets*: the text of assets.xml. *is_there*: whether there is speech in that folder.
pub fn speech(
    game: &Game,
    assets: &[u8],
    picked: Option<&str>,
    is_there: impl Fn(&str) -> bool,
) -> Result<String, String> {
    let lost = |what: &str| format!("NOT FOUND: {what}");
    let program = Program::open(&game.exe())?;
    let number = program.located(ASSET.0, ASSET.1).and_then(|own| own.1.get(1..5)?.try_into().ok());
    let number = i32::from_le_bytes(number.ok_or_else(|| lost("the asset of the languages"))?);
    let own = asset(assets, number).ok_or_else(|| lost(&format!("the asset {number}")))?;
    let names = Languages::read(game)?.names;
    let from = sources(game.which);
    let text = |name| Ok::<_, String>(Node::read(&String::from_utf8_lossy(&game.bytes(name)?)));
    let found =
        spoken(&own, &text(from.templates)?, &text(from.properties)?, &names, picked, is_there);
    found.ok_or_else(|| lost("a language with a speech of its own"))
}

fn spoken(
    own: &Node,
    templates: &Node,
    usual: &Node,
    names: &[String],
    picked: Option<&str>,
    is_there: impl Fn(&str) -> bool,
) -> Option<String> {
    let said = own.child("values").and_then(|own| down(own, &LANGUAGES))?;
    let template = own.child("template").map(|own| own.text.as_str()).unwrap_or_default();
    let is_it = |own: &Node| own.name == "template" && own.value("name") == template;
    let template =
        first(templates, &|own| down(own.child("properties").filter(|_| is_it(own))?, &LANGUAGES));
    // What counts for each of a list is with the usual values of its box.
    let usual = first(usual, &|own| {
        let own = Some(own).filter(|own| own.name == "defaultcontainervalues")?;
        down(own, &LANGUAGES)?.child(KIND)
    });
    let get = |name: &str, what: &str| {
        let small = name.to_lowercase();
        let (one, before) = (said.child(&small), template.and_then(|own| own.child(&small)));
        one.and_then(|own| own.child(what)).or_else(|| before?.child(what))
    };
    let folder = |name: &str| {
        let own = get(name, "audiolanguage").map(|own| own.text.clone()).unwrap_or_default();
        Some(own).filter(|own| !own.is_empty() && is_there(own))
    };
    let first = || {
        names.iter().find_map(|name| {
            let kind = get(name, KIND).or(usual)?;
            folder(name).filter(|_| kind.text == *name)
        })
    };
    picked.and_then(folder).or_else(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_nothing_picked_hears_the_first_language_that_has_its_own_speech() {
        let list = |inside: &str| {
            format!("<LanguageConfig><Languages>{inside}</Languages></LanguageConfig>")
        };
        let own = list(
            "<One><AudioLanguage>b</AudioLanguage></One>\
             <Two><AudioLanguage>a</AudioLanguage><AudioLanguageType>Two</AudioLanguageType></Two>\
             <Three><AudioLanguage>c</AudioLanguage></Three>\
             <Four><AudioLanguage>c</AudioLanguage></Four>",
        );
        let text = format!(
            "<Assets><Asset><Values><Standard><GUID>5</GUID></Standard></Values></Asset><Asset><Template>L</Template>\
             <Values><Standard><GUID>7</GUID></Standard>{own}</Values></Asset></Assets>"
        );
        let own = asset(text.as_bytes(), 7).unwrap();
        let three = list("<Three><AudioLanguageType>Three</AudioLanguageType></Three>");
        let templates = Node::read(&format!(
            "<Templates><Group><Template><Name>L</Name><Properties>{three}</Properties></Template></Group></Templates>"
        ));
        let usual = list("<AudioLanguageType>One</AudioLanguageType>");
        let usual =
            Node::read(&format!("<P><DefaultContainerValues>{usual}</DefaultContainerValues></P>"));
        let names = ["One", "Two", "Three", "Four"].map(String::from);
        let hears = |there: &[&str]| {
            spoken(&own, &templates, &usual, &names, None, |own| there.contains(&own))
        };
        assert_eq!(hears(&["a", "b", "c"]).as_deref(), Some("b"));
        assert_eq!(hears(&["a", "c"]).as_deref(), Some("a"));
        assert_eq!(hears(&["c"]).as_deref(), Some("c"));
        assert_eq!(hears(&[]), None);
        // The speech of Four is not its own, and is heard all the same when it is picked; what is not there is not.
        let picked = |name, there: &[&str]| {
            spoken(&own, &templates, &usual, &names, Some(name), |own| there.contains(&own))
        };
        assert_eq!(picked("Four", &["a", "b", "c"]).as_deref(), Some("c"));
        assert_eq!(picked("Three", &["a", "b", "c"]).as_deref(), Some("c"));
        assert_eq!(picked("Three", &["a", "b"]).as_deref(), Some("b"));
    }
}
