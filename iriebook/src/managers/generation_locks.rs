//! Machine-local chapter generation ownership.
//!
//! A generation lock is a runtime fact about this process, never portable state: it is not
//! written to disk, not committed, and not reconstructed from operation status. Crash release
//! is therefore automatic, because the process that held it no longer exists.
//!
//! The registry is deliberately a separate, cheap query surface. Reading lock state must never
//! take the edition write lease, or a chapter-local lock would silently become an edition-wide
//! one and the UI would serialize against generation for every chapter.

use crate::utilities::{translation::EditionId, translation_chapters::ChapterId};
use anyhow::{Result, ensure};
use std::{
    collections::{HashMap, HashSet},
    sync::{RwLock, TryLockError},
    time::Duration,
};

#[derive(Debug, Default)]
pub struct ChapterGenerationLocks {
    held: RwLock<HashMap<EditionId, HashSet<ChapterId>>>,
}

impl ChapterGenerationLocks {
    pub fn new() -> Self {
        Self::default()
    }

    /// Take ownership of one chapter. The guard releases on drop, including on the error path
    /// of a failed batch, so a crash or a panic cannot strand a chapter.
    pub fn acquire(
        &self,
        edition: EditionId,
        chapter: ChapterId,
    ) -> Result<ChapterGenerationLease<'_>> {
        ensure!(!chapter.is_nil(), "Chapter identity must not be nil");
        tracing::info!(edition = %edition, chapter = %chapter, "chapter generation lock waiting");
        const ATTEMPTS: usize = 200;
        let mut attempt = 0;
        let mut held = loop {
            match self.held.try_write() {
                Ok(held) => break held,
                Err(TryLockError::WouldBlock) if attempt + 1 < ATTEMPTS => {
                    attempt += 1;
                    tracing::info!(
                        edition = %edition,
                        chapter = %chapter,
                        attempt,
                        "chapter generation lock would_block; retrying"
                    );
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(TryLockError::WouldBlock) => {
                    anyhow::bail!(
                        "Chapter generation ownership bookkeeping is busy; retry the operation"
                    );
                }
                Err(TryLockError::Poisoned(_)) => {
                    anyhow::bail!(
                        "Chapter generation ownership is unavailable; retry the operation"
                    );
                }
            }
        };
        tracing::info!(edition = %edition, chapter = %chapter, "chapter generation lock registry acquired");
        let entry = held.entry(edition).or_default();
        ensure!(
            entry.insert(chapter),
            "This chapter is already being generated; wait for it to finish or cancel it"
        );
        Ok(ChapterGenerationLease {
            locks: self,
            edition,
            chapter,
        })
    }

    /// Read-only, lease-free answer for presentation. Never inspects files or operation
    /// records: those are different facts with their own owners.
    pub fn generating(&self, edition: EditionId) -> Vec<ChapterId> {
        let mut chapters = self
            .read()
            .map(|held| {
                held.get(&edition)
                    .map(|chapters| chapters.iter().copied().collect::<Vec<_>>())
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        chapters.sort();
        chapters
    }

    pub fn is_generating(&self, edition: EditionId, chapter: ChapterId) -> bool {
        self.read()
            .map(|held| {
                held.get(&edition)
                    .is_some_and(|chapters| chapters.contains(&chapter))
            })
            .unwrap_or(false)
    }

    fn read(
        &self,
    ) -> Result<std::sync::RwLockReadGuard<'_, HashMap<EditionId, HashSet<ChapterId>>>> {
        self.held
            .read()
            .map_err(|_| anyhow::anyhow!("Chapter generation ownership is unavailable"))
    }

    fn release(&self, edition: EditionId, chapter: ChapterId) {
        if let Ok(mut held) = self.held.write()
            && let Some(chapters) = held.get_mut(&edition)
        {
            chapters.remove(&chapter);
            if chapters.is_empty() {
                held.remove(&edition);
            }
        }
    }
}

/// One chapter held for the duration of a generation run. No mutex guard survives an await:
/// the registry is only locked while inserting or removing.
#[derive(Debug)]
pub struct ChapterGenerationLease<'a> {
    locks: &'a ChapterGenerationLocks,
    edition: EditionId,
    chapter: ChapterId,
}

impl ChapterGenerationLease<'_> {
    pub fn chapter(&self) -> ChapterId {
        self.chapter
    }
}

impl Drop for ChapterGenerationLease<'_> {
    fn drop(&mut self) {
        tracing::info!(edition = %self.edition, chapter = %self.chapter, "chapter generation lease dropping");
        self.locks.release(self.edition, self.chapter);
        tracing::info!(edition = %self.edition, chapter = %self.chapter, "chapter generation lease dropped");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_acquire_for_the_same_chapter_is_refused() {
        let locks = ChapterGenerationLocks::new();
        let edition = EditionId::new();
        let chapter = ChapterId::new();
        let held = locks.acquire(edition, chapter).unwrap();
        let error = locks.acquire(edition, chapter).unwrap_err();
        assert!(
            error.to_string().contains("already being generated"),
            "{error}"
        );
        drop(held);
        assert!(!locks.is_generating(edition, chapter));
        // Released chapters are available again.
        locks.acquire(edition, chapter).unwrap();
    }

    #[test]
    fn other_chapters_stay_available_and_queryable() {
        let locks = ChapterGenerationLocks::new();
        let edition = EditionId::new();
        let first = ChapterId::new();
        let second = ChapterId::new();
        let _held = locks.acquire(edition, first).unwrap();
        assert!(locks.is_generating(edition, first));
        assert!(!locks.is_generating(edition, second));
        assert_eq!(locks.generating(edition), vec![first]);
        // A different edition is independent.
        assert!(locks.generating(EditionId::new()).is_empty());
        let _other = locks.acquire(edition, second).unwrap();
        let mut expected = vec![first, second];
        expected.sort();
        assert_eq!(locks.generating(edition), expected);
    }

    #[test]
    fn dropping_the_guard_is_the_only_release_path() {
        let locks = ChapterGenerationLocks::new();
        let edition = EditionId::new();
        let chapter = ChapterId::new();
        {
            let _held = locks.acquire(edition, chapter).unwrap();
            assert!(locks.is_generating(edition, chapter));
        }
        assert!(!locks.is_generating(edition, chapter));
    }
}
