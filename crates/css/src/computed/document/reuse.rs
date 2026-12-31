//! Pass-local computed-style reuse cache.

use crate::cascade::ResolvedStyle;

use super::{
    super::style::ComputedStyle, error::ComputedStyleResolutionError,
    materialize::compute_with_basis, model::ComputedStyleReuseStats,
};

// Each cache belongs to one immutable viewport basis. Prefix seeds have
// already passed independent resolved and computed compatibility checks.
#[derive(Default)]
pub(super) struct ComputedStyleReuseCache {
    basis: crate::values::ViewportBasis,
    entries: Vec<ComputedStyleReuseEntry>,
    stats: ComputedStyleReuseStats,
}

impl ComputedStyleReuseCache {
    pub(super) fn new(basis: crate::values::ViewportBasis) -> Self {
        Self {
            basis,
            ..Self::default()
        }
    }

    pub(super) fn seed(
        &mut self,
        resolved_style: &ResolvedStyle,
        parent_style: Option<&ComputedStyle>,
        computed: &ComputedStyle,
    ) {
        if resolved_style.image_dimensions != Default::default() {
            return;
        }
        if self
            .entries
            .iter()
            .any(|entry| entry.resolved == *resolved_style && entry.parent.as_ref() == parent_style)
        {
            return;
        }

        self.entries.push(ComputedStyleReuseEntry {
            resolved: resolved_style.clone(),
            parent: parent_style.cloned(),
            computed: computed.clone(),
        });
    }

    pub(super) fn lookup_or_compute(
        &mut self,
        resolved_style: &ResolvedStyle,
        parent_style: Option<&ComputedStyle>,
    ) -> Result<ComputedStyle, ComputedStyleResolutionError> {
        // Unique owner dimensions must not turn a linear memo table into
        // a quadratic pass over the document's image inventory.
        if resolved_style.image_dimensions != Default::default() {
            self.stats.misses = self.stats.misses.saturating_add(1);
            return compute_with_basis(resolved_style, parent_style, self.basis);
        }
        if let Some(entry) = self.entries.iter().find(|entry| {
            entry.resolved == *resolved_style && entry.parent.as_ref() == parent_style
        }) {
            self.stats.hits = self.stats.hits.saturating_add(1);
            return Ok(entry.computed.clone());
        }

        self.stats.misses = self.stats.misses.saturating_add(1);
        let computed = compute_with_basis(resolved_style, parent_style, self.basis)?;
        self.entries.push(ComputedStyleReuseEntry {
            resolved: resolved_style.clone(),
            parent: parent_style.cloned(),
            computed: computed.clone(),
        });
        Ok(computed)
    }

    pub(super) fn stats(&self) -> ComputedStyleReuseStats {
        self.stats
    }
}

struct ComputedStyleReuseEntry {
    resolved: ResolvedStyle,
    parent: Option<ComputedStyle>,
    computed: ComputedStyle,
}
