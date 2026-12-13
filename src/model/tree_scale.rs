//! Tree size policy for deciding when the full in-memory view is unsafe.

/// People above this count open in large-tree mode.
pub const DEFAULT_LARGE_TREE_PEOPLE_THRESHOLD: i64 = 50_000;

/// Row counts for the tree's core record types.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TreeScale {
    pub people: i64,
    pub families: i64,
    pub events: i64,
}

/// How the window should load a tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeMode {
    /// Load people, rows and the full graph into memory.
    Full,
    /// Keep only aggregate counts and use search-first browsing.
    Large,
}

/// Decides between full-tree and large-tree loading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LargeTreePolicy {
    pub people_threshold: i64,
}

impl Default for LargeTreePolicy {
    fn default() -> Self {
        Self {
            people_threshold: DEFAULT_LARGE_TREE_PEOPLE_THRESHOLD,
        }
    }
}

impl LargeTreePolicy {
    pub fn mode(self, scale: TreeScale) -> TreeMode {
        if scale.people > self.people_threshold {
            TreeMode::Large
        } else {
            TreeMode::Full
        }
    }

    pub fn is_large(self, scale: TreeScale) -> bool {
        self.mode(scale) == TreeMode::Large
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scale(people: i64) -> TreeScale {
        TreeScale {
            people,
            families: people / 2,
            events: people * 2,
        }
    }

    #[test]
    fn threshold_is_exclusive_for_the_full_view() {
        let policy = LargeTreePolicy {
            people_threshold: 100,
        };
        assert_eq!(policy.mode(scale(99)), TreeMode::Full);
        assert_eq!(policy.mode(scale(100)), TreeMode::Full);
        assert_eq!(policy.mode(scale(101)), TreeMode::Large);
    }

    #[test]
    fn default_threshold_matches_the_documented_large_tree_boundary() {
        let policy = LargeTreePolicy::default();
        assert_eq!(policy.people_threshold, 50_000);
        assert!(!policy.is_large(scale(50_000)));
        assert!(policy.is_large(scale(50_001)));
    }
}
