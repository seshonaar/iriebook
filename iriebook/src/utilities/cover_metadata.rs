//! Pure edition-metadata to cover-merge-field mapping.

use crate::utilities::types::BookMetadata;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoverMergeFields {
    pub title: String,
    pub series: Option<String>,
    pub volume: Option<String>,
    pub author: String,
    pub blurb: Option<String>,
}

impl CoverMergeFields {
    pub fn new(title: impl Into<String>, author: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            series: None,
            volume: None,
            author: author.into(),
            blurb: None,
        }
    }

    pub fn from_metadata(metadata: &BookMetadata, blurb: Option<String>) -> Self {
        Self {
            title: metadata.title.clone(),
            series: metadata.belongs_to_collection.clone(),
            volume: metadata.group_position.map(|position| position.to_string()),
            author: metadata.author.clone(),
            blurb,
        }
    }

    pub fn with_series(mut self, series: impl Into<String>) -> Self {
        self.series = Some(series.into());
        self
    }

    pub fn with_volume(mut self, volume: impl Into<String>) -> Self {
        self.volume = Some(volume.into());
        self
    }

    pub fn with_blurb(mut self, blurb: impl Into<String>) -> Self {
        self.blurb = Some(blurb.into());
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.title.trim().is_empty() {
            return Err("the merge record needs a non-empty Title".to_string());
        }
        if self.author.trim().is_empty() {
            return Err("the merge record needs a non-empty Author".to_string());
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "cover_metadata_tests.rs"]
mod tests;
