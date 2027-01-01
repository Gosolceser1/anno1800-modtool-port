//! The portraits that the game's `assets.xml` lists: every asset with the template `Portrait`.
//!
//! The file is some hundred megabytes of plain XML; only the few tags that are needed are looked
//! for, as text, inside each asset.

/// The camera file that the game names for a portrait that names none (`properties.xml`).
pub const DEFAULT_CAMERA: &str = "data/config/portraitcam/default.portraitcam";

/// One portrait of the game.
#[derive(Clone, Debug, PartialEq)]
pub struct PortraitAsset {
    pub guid: i64,
    pub name: String,
    /// The model: `Object/Variations/Item/Filename`.
    pub cfg: String,
    /// Every `CamFile` of the asset with the tag that holds it (`VideoLeft`, `Monument`, ...), in
    /// the order of the file.
    pub cameras: Vec<(String, String)>,
    /// `AmbientName`: the light document, if the asset names one.
    pub ambient: Option<String>,
}

/// The text between `<tag>` and `</tag>`, the first time it comes, with its blanks.
fn whole<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let begins = text.find(&format!("<{tag}>"))? + tag.len() + 2;
    let ends = text[begins..].find(&format!("</{tag}>"))?;
    Some(&text[begins..begins + ends])
}

/// The same without the blanks around it.
fn inside<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    whole(text, tag).map(str::trim)
}

/// The few signs that XML writes in another way.
fn plain(text: &str) -> String {
    text.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&apos;", "'")
}

impl PortraitAsset {
    /// The camera file for the usual look at the portrait: the one the game shows on the right
    /// of a talk, else the left one, else the first that the asset names, else the game's default.
    pub fn camera(&self) -> &str {
        let of = |tag: &str| self.cameras.iter().find(|own| own.0 == tag).map(|own| own.1.as_str());
        of("VideoRight")
            .or(of("VideoLeft"))
            .or(self.cameras.first().map(|own| own.1.as_str()))
            .unwrap_or(DEFAULT_CAMERA)
    }

    /// A name for a file: the GUID and the asset's name without signs that a path cannot have.
    pub fn file_name(&self) -> String {
        let kept = |sign: char| {
            if sign.is_ascii_alphanumeric() || "-_.".contains(sign) { sign } else { '_' }
        };
        let name: String = self.name.chars().map(kept).collect();
        format!("{}_{}", self.guid, name.trim_matches('_'))
    }
}

/// All portraits in the text of an `assets.xml`, in its order. An asset without a GUID or a
/// model is named in the second list and left out.
pub fn portraits(text: &str) -> (Vec<PortraitAsset>, Vec<String>) {
    let (mut found, mut left_out) = (Vec::new(), Vec::new());
    let mut rest = text;
    while let Some(at) = rest.find("<Template>Portrait</Template>") {
        rest = &rest[at + 1..];
        // An asset holds no other asset: it ends where the next `</Asset>` stands.
        let own = &rest[..rest.find("</Asset>").unwrap_or(rest.len())];
        let standard = inside(own, "Standard").unwrap_or_default();
        let name = plain(inside(standard, "Name").unwrap_or_default());
        let guid = inside(standard, "GUID").and_then(|own| own.parse().ok());
        let cfg = inside(own, "Variations").and_then(|own| inside(own, "Filename"));
        let (Some(guid), Some(cfg)) = (guid, cfg.filter(|own| !own.is_empty())) else {
            left_out.push(format!("a portrait named {name:?} without a GUID or a model"));
            continue;
        };
        let mut cameras = Vec::new();
        let mut left = own;
        while let Some(at) = left.find("<CamFile>") {
            // The tag that opened last before it holds it.
            let before = &left[..at];
            let holder =
                before.rfind('<').map(|from| before[from + 1..].trim_end().trim_end_matches('>'));
            let file = inside(&left[at..], "CamFile").unwrap_or_default();
            cameras.push((holder.unwrap_or_default().to_owned(), plain(file)));
            left = &left[at + 1..];
        }
        // The name may end with a blank that belongs to it ("Portrait Light ").
        let ambient = whole(own, "AmbientName").map(plain);
        found.push(PortraitAsset { guid, name, cfg: plain(cfg), cameras, ambient });
    }
    (found, left_out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_portraits_of_a_text_are_found() {
        let text = "<Asset><Template>Other</Template></Asset>
            <Asset><Template>Portrait</Template><Values><Portrait>
            <PortraitCameraAmbientConfig><AmbientName>Portrait Light </AmbientName>
            <VideoLeft><CamFile>a.portraitcamleft</CamFile></VideoLeft>
            <VideoRight>
              <CamFile>a.portraitcamright</CamFile>
            </VideoRight></PortraitCameraAmbientConfig></Portrait>
            <Standard><GUID>7</GUID><Name>one &amp; (two)</Name></Standard>
            <Object><Variations><Item><Filename>data/a.cfg</Filename></Item></Variations></Object>
            </Values></Asset>
            <Asset><Template>Portrait</Template><Standard><GUID>8</GUID><Name>b</Name></Standard>
            <Object><Variations><Item><Filename>data/b.cfg</Filename></Item></Variations></Object></Asset>
            <Asset><Template>Portrait</Template><Standard><Name>c</Name></Standard></Asset>";
        let (found, left_out) = portraits(text);
        assert_eq!((found.len(), left_out.len()), (2, 1));
        assert_eq!(
            (found[0].guid, found[0].name.as_str(), found[0].cfg.as_str()),
            (7, "one & (two)", "data/a.cfg")
        );
        assert_eq!(found[0].cameras[0], ("VideoLeft".to_owned(), "a.portraitcamleft".to_owned()));
        assert_eq!(found[0].camera(), "a.portraitcamright");
        assert_eq!(found[0].ambient.as_deref(), Some("Portrait Light "));
        assert_eq!(found[0].file_name(), "7_one____two");
        assert_eq!((found[1].camera(), &found[1].ambient), (DEFAULT_CAMERA, &None));
    }
}
