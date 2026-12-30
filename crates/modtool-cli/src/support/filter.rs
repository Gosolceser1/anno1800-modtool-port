//! Glob compilation and matching for repeatable `--filter` patterns.

use anyhow::{Context, Result};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};

pub(crate) fn build_filter(patterns: &[String]) -> Result<Option<GlobSet>> {
    if patterns.is_empty() {
        return Ok(None);
    }
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        let glob = GlobBuilder::new(pattern)
            .literal_separator(false)
            .build()
            .with_context(|| format!("invalid --filter glob {pattern:?}"))?;
        builder.add(glob);
    }
    Ok(Some(builder.build().context("cannot build filter set")?))
}

pub(crate) fn filter_matches(set: &GlobSet, raw_path: &str) -> bool {
    set.is_match(raw_path.replace('\\', "/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_filter_matches_everything() {
        assert!(build_filter(&[]).unwrap().is_none());
    }

    #[test]
    fn glob_filter_matches_paths_with_either_separator() {
        let filter = build_filter(&["*config/*.xml".into()]).unwrap().unwrap();
        assert!(filter_matches(&filter, "data/config/assets.xml"));
        assert!(filter_matches(&filter, r"data\config\assets.xml"));
        assert!(!filter_matches(&filter, "data/graphics/x.dds"));
    }
}
