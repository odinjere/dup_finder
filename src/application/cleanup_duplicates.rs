//! Application layer - Cleanup Use Case

use crate::domain::{Cleaner, CleanupError, DuplicateGroup, FileInfo};

/// Use case for cleaning up duplicate files
pub struct CleanupDuplicatesUseCase<C>
where
    C: Cleaner,
{
    cleaner: C,
}

impl<C> CleanupDuplicatesUseCase<C>
where
    C: Cleaner,
{
    pub fn new(cleaner: C) -> Self {
        Self { cleaner }
    }

    /// Interactive cleanup - prompts user for each group
    pub fn interactive(&self, groups: &[DuplicateGroup]) -> Result<usize, CleanupError> {
        self.cleaner.interactive_cleanup(groups)
    }

    /// Dry-run cleanup - returns what would be deleted without deleting
    pub fn dry_run<'a>(&self, groups: &'a [DuplicateGroup]) -> Vec<&'a FileInfo> {
        self.cleaner.dry_run(groups)
    }
}