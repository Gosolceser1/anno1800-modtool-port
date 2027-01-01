//! What the style report (`style_report`) found of each picture of an object, for the colours that the viewer lays on
//! the model. The report itself sets them where it chooses its words, so the two never differ.
use std::collections::BTreeMap;

/// By which measure a picture is judged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JudgedBy {
    Sharpness,
    Brightness,
}

/// In the order in which one counts more than the other: a picture can stand in several materials.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mark {
    Fits,
    TooLittle,
    TooMuch,
}

impl Mark {
    /// Of `is_more`: Some(false) is too little, Some(true) too much.
    fn of(is_more: Option<bool>) -> Self {
        match is_more {
            None => Self::Fits,
            Some(false) => Self::TooLittle,
            Some(true) => Self::TooMuch,
        }
    }
}

/// The marks of the pictures, by their names in the game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks(BTreeMap<String, [Option<Mark>; 2]>);

impl Marks {
    pub(crate) fn sets(&mut self, file: &str, by: JudgedBy, is_more: Option<bool>) {
        let own = &mut self.0.entry(file.to_owned()).or_default()[by as usize];
        *own = (*own).max(Some(Mark::of(is_more)));
    }

    /// None: it was not compared.
    pub fn of(&self, file: &str, by: JudgedBy) -> Option<Mark> {
        self.0.get(file)?[by as usize]
    }

    /// Those of another object, too.
    pub fn takes(&mut self, other: &Self) {
        for (file, own) in &other.0 {
            let all = self.0.entry(file.clone()).or_default();
            all.iter_mut().zip(own).for_each(|(all, own)| *all = (*all).max(*own));
        }
    }

    /// How many pictures have that mark.
    pub fn count(&self, by: JudgedBy, mark: Mark) -> usize {
        self.0.values().filter(|own| own[by as usize] == Some(mark)).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_stands_out_once_stands_out() {
        let mut own = Marks::default();
        own.sets("a.dds", JudgedBy::Brightness, Some(true));
        own.sets("a.dds", JudgedBy::Brightness, None);
        own.sets("b.dds", JudgedBy::Sharpness, Some(false));
        assert_eq!(own.of("a.dds", JudgedBy::Brightness), Some(Mark::TooMuch));
        assert_eq!(own.of("a.dds", JudgedBy::Sharpness), None);
        let mut other = Marks::default();
        other.sets("b.dds", JudgedBy::Sharpness, None);
        other.takes(&own);
        assert_eq!(other.of("b.dds", JudgedBy::Sharpness), Some(Mark::TooLittle));
        assert_eq!(other.count(JudgedBy::Brightness, Mark::TooMuch), 1);
    }
}
