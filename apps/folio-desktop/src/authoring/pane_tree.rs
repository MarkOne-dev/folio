//! Recursive split-pane tree model for draggable editor and preview tabs.

use folio_kernel::DocumentId;

/// Stable identifier for a leaf or split node inside [`PaneTree`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PaneId(pub u64);

/// Orientation along which a split container arranges its child panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitAxis {
    /// Children placed side-by-side (left to right).
    Horizontal,
    /// Children stacked vertically (top to bottom).
    Vertical,
}

/// Target region when dropping a dragged tab onto a pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropPlacement {
    /// Place inside the target pane's tab bar.
    Center,
    /// Split the target pane and place the new pane to its left.
    Left,
    /// Split the target pane and place the new pane to its right.
    Right,
    /// Split the target pane and place the new pane above it.
    Top,
    /// Split the target pane and place the new pane below it.
    Bottom,
}

impl DropPlacement {
    /// Returns the split axis and whether the new pane precedes the target (`true` = before).
    #[must_use]
    pub const fn split_spec(self) -> Option<(SplitAxis, bool)> {
        match self {
            Self::Center => None,
            Self::Left => Some((SplitAxis::Horizontal, true)),
            Self::Right => Some((SplitAxis::Horizontal, false)),
            Self::Top => Some((SplitAxis::Vertical, true)),
            Self::Bottom => Some((SplitAxis::Vertical, false)),
        }
    }
}

/// Content item represented by a tab inside a leaf pane.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PaneTab {
    /// Source document editor tab.
    Document(DocumentId),
    /// Independent live preview tab for a document.
    Preview(DocumentId),
    /// Direct image asset viewer tab (no text editor or separate preview pane).
    Image(DocumentId),
    /// Interactive PTY terminal tab docked in the center workspace.
    Terminal(DocumentId),
}

impl PaneTab {
    /// Returns the underlying document identifier regardless of tab kind.
    #[must_use]
    pub const fn document_id(&self) -> &DocumentId {
        match self {
            Self::Document(id) | Self::Preview(id) | Self::Image(id) | Self::Terminal(id) => id,
        }
    }

    /// Returns `true` when this tab is an editable source document.
    #[must_use]
    pub const fn is_document(&self) -> bool {
        matches!(self, Self::Document(_))
    }

    /// Returns `true` when this tab is an independent preview tab.
    #[must_use]
    pub const fn is_preview(&self) -> bool {
        matches!(self, Self::Preview(_))
    }

    /// Returns `true` when this tab displays an image asset directly.
    #[must_use]
    pub const fn is_image(&self) -> bool {
        matches!(self, Self::Image(_))
    }

    /// Returns `true` when this tab is a center-pane PTY terminal.
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        matches!(self, Self::Terminal(_))
    }
}

/// Recursive node inside [`PaneTree`].
#[derive(Debug, Clone)]
pub enum PaneNode {
    /// Terminal pane containing one or more tabs.
    Leaf {
        /// Unique pane identifier.
        id: PaneId,
        /// Ordered tabs belonging to this pane.
        tabs: Vec<PaneTab>,
        /// Currently selected tab in this pane.
        active: Option<PaneTab>,
    },
    /// Split container holding two or more child nodes along `axis`.
    Split {
        /// Unique split container identifier.
        id: PaneId,
        /// Layout orientation.
        axis: SplitAxis,
        /// Ordered child panes.
        children: Vec<PaneNode>,
    },
}

/// Manages a Zed-style recursive tree of split panes and their active focus.
#[derive(Debug, Default)]
pub struct PaneTree {
    root: Option<PaneNode>,
    focused: Option<PaneId>,
    next_id: u64,
}

impl PaneTree {
    /// Creates an empty pane tree.
    #[must_use]
    pub fn new() -> Self {
        Self {
            root: None,
            focused: None,
            next_id: 1,
        }
    }

    /// Removes all panes and clears focus.
    pub fn clear(&mut self) {
        self.root = None;
        self.focused = None;
    }

    /// Returns the root node of the tree, if any.
    #[must_use]
    pub const fn root(&self) -> Option<&PaneNode> {
        self.root.as_ref()
    }

    /// Returns the currently focused leaf pane identifier.
    #[must_use]
    pub const fn focused(&self) -> Option<PaneId> {
        self.focused
    }

    /// Sets focus to `pane_id` if that leaf exists in the tree.
    pub fn focus(&mut self, pane_id: PaneId) {
        if self.find_leaf(pane_id).is_some() {
            self.focused = Some(pane_id);
        }
    }

    /// Returns the active tab of `pane_id`.
    #[must_use]
    pub fn active_tab_of(&self, pane_id: PaneId) -> Option<&PaneTab> {
        match self.find_leaf(pane_id) {
            Some(PaneNode::Leaf { active, .. }) => active.as_ref(),
            _ => None,
        }
    }

    /// Returns the document ID of the focused pane's active tab.
    #[must_use]
    pub fn active_document(&self) -> Option<DocumentId> {
        let focused = self.focused?;
        self.active_tab_of(focused)
            .map(|tab| tab.document_id().clone())
    }

    /// Returns all leaf pane identifiers in visual traversal order.
    #[must_use]
    pub fn pane_ids(&self) -> Vec<PaneId> {
        let mut ids = Vec::new();
        if let Some(root) = &self.root {
            collect_leaf_ids(root, &mut ids);
        }
        ids
    }

    /// Opens `tab` in an existing pane that already holds it, or in the focused pane.
    pub fn open_tab(&mut self, tab: PaneTab) -> PaneId {
        if let Some(existing_pane) = self.find_pane_with_tab(&tab) {
            self.activate_tab(existing_pane, &tab);
            return existing_pane;
        }
        let target = self
            .focused
            .filter(|id| self.find_leaf(*id).is_some())
            .unwrap_or_else(|| self.ensure_root());
        self.open_tab_in_pane(target, tab);
        target
    }

    /// Inserts (or selects) `tab` inside `pane_id` and focuses `pane_id`.
    pub fn open_tab_in_pane(&mut self, pane_id: PaneId, tab: PaneTab) {
        if let Some(PaneNode::Leaf { tabs, active, .. }) = self.find_leaf_mut(pane_id) {
            if !tabs.contains(&tab) {
                tabs.push(tab.clone());
            }
            *active = Some(tab);
            self.focused = Some(pane_id);
        }
    }

    /// Activates `tab` in `pane_id` and focuses `pane_id`.
    pub fn activate_tab(&mut self, pane_id: PaneId, tab: &PaneTab) {
        if let Some(PaneNode::Leaf { tabs, active, .. }) = self.find_leaf_mut(pane_id)
            && tabs.contains(tab)
        {
            *active = Some(tab.clone());
            self.focused = Some(pane_id);
        }
    }

    /// Closes `tab` inside `pane_id`, collapsing empty panes and normalizing splits.
    pub fn close_tab(&mut self, pane_id: PaneId, tab: &PaneTab) {
        let Some(PaneNode::Leaf { tabs, active, .. }) = self.find_leaf_mut(pane_id) else {
            return;
        };
        let Some(pos) = tabs.iter().position(|item| item == tab) else {
            return;
        };
        tabs.remove(pos);
        if active.as_ref() == Some(tab) {
            *active = if tabs.is_empty() {
                None
            } else {
                let next_idx = pos.min(tabs.len() - 1);
                Some(tabs[next_idx].clone())
            };
        }
        self.prune_empty();
    }

    /// Removes all [`PaneTab::Preview`] tabs (used when switching back to `FollowFocus`).
    pub fn remove_preview_tabs(&mut self) {
        if let Some(root) = &mut self.root {
            strip_tabs_where(root, &PaneTab::is_preview);
        }
        self.prune_empty();
    }

    /// Removes any tabs referencing `rel_path` (or files inside `rel_path` when `is_dir` is true).
    pub fn close_tabs_for_path(&mut self, rel_path: &std::path::Path, is_dir: bool) {
        let rel_str = rel_path.to_string_lossy();
        let prefix = format!("{rel_str}/");
        if let Some(root) = &mut self.root {
            strip_tabs_where(root, &|tab| {
                let id_str = tab.document_id().as_str();
                if is_dir {
                    id_str == rel_str.as_ref() || id_str.starts_with(&prefix)
                } else {
                    id_str == rel_str.as_ref()
                }
            });
        }
        self.prune_empty();
    }

    /// Drops a dragged `tab` from `source_pane` onto `target_pane` at `placement`.
    ///
    /// Returns the pane ID that now owns the dropped tab.
    pub fn drop_tab(
        &mut self,
        source_pane: PaneId,
        tab: PaneTab,
        target_pane: PaneId,
        placement: DropPlacement,
        insert_index: Option<usize>,
    ) -> PaneId {
        if self.find_leaf(target_pane).is_none() {
            return source_pane;
        }

        match placement.split_spec() {
            None => self.drop_into_tab_bar(source_pane, tab, target_pane, insert_index),
            Some((axis, insert_before)) => {
                // Splitting a single-tab pane against itself is a no-op.
                if source_pane == target_pane
                    && self
                        .pane_tab_count(source_pane)
                        .is_some_and(|count| count <= 1)
                {
                    self.focused = Some(target_pane);
                    return target_pane;
                }

                self.remove_tab_without_pruning(source_pane, &tab);
                let new_pane_id = self.alloc_id();
                let new_leaf = PaneNode::Leaf {
                    id: new_pane_id,
                    tabs: vec![tab.clone()],
                    active: Some(tab),
                };
                let split_id = self.alloc_id();
                if let Some(root) = &mut self.root {
                    insert_split_node(root, target_pane, axis, insert_before, new_leaf, split_id);
                }
                self.prune_empty();
                self.focused = Some(new_pane_id);
                new_pane_id
            }
        }
    }

    /// Splits `pane_id` along `axis` with its active tab (moving if >1 tab, or cloning if 1 tab).
    pub fn split_active(&mut self, pane_id: PaneId, axis: SplitAxis) -> Option<PaneId> {
        let (active_tab, tab_count) = match self.find_leaf(pane_id) {
            Some(PaneNode::Leaf { tabs, active, .. }) => (active.clone()?, tabs.len()),
            _ => return None,
        };

        if tab_count > 1 {
            self.remove_tab_without_pruning(pane_id, &active_tab);
        }

        let new_pane_id = self.alloc_id();
        let new_leaf = PaneNode::Leaf {
            id: new_pane_id,
            tabs: vec![active_tab.clone()],
            active: Some(active_tab),
        };
        let split_id = self.alloc_id();
        if let Some(root) = &mut self.root {
            insert_split_node(root, pane_id, axis, false, new_leaf, split_id);
        }
        self.prune_empty();
        self.focused = Some(new_pane_id);
        Some(new_pane_id)
    }

    fn drop_into_tab_bar(
        &mut self,
        source_pane: PaneId,
        tab: PaneTab,
        target_pane: PaneId,
        insert_index: Option<usize>,
    ) -> PaneId {
        if source_pane == target_pane {
            if let Some(PaneNode::Leaf { tabs, active, .. }) = self.find_leaf_mut(target_pane)
                && let Some(old_idx) = tabs.iter().position(|item| item == &tab)
            {
                let item = tabs.remove(old_idx);
                let mut target_idx = insert_index.unwrap_or(tabs.len());
                if old_idx < target_idx {
                    target_idx = target_idx.saturating_sub(1);
                }
                let bounded = target_idx.min(tabs.len());
                tabs.insert(bounded, item.clone());
                *active = Some(item);
                self.focused = Some(target_pane);
            }
            return target_pane;
        }

        self.remove_tab_without_pruning(source_pane, &tab);
        if let Some(PaneNode::Leaf { tabs, active, .. }) = self.find_leaf_mut(target_pane) {
            if let Some(existing_idx) = tabs.iter().position(|item| item == &tab) {
                tabs.remove(existing_idx);
            }
            let bounded = insert_index.unwrap_or(tabs.len()).min(tabs.len());
            tabs.insert(bounded, tab.clone());
            *active = Some(tab);
        }
        self.prune_empty();
        self.focused = Some(target_pane);
        target_pane
    }

    fn alloc_id(&mut self) -> PaneId {
        let id = PaneId(self.next_id);
        self.next_id += 1;
        id
    }

    fn ensure_root(&mut self) -> PaneId {
        if let Some(id) = self.pane_ids().into_iter().next() {
            return id;
        }
        let id = self.alloc_id();
        self.root = Some(PaneNode::Leaf {
            id,
            tabs: Vec::new(),
            active: None,
        });
        self.focused = Some(id);
        id
    }

    fn pane_tab_count(&self, pane_id: PaneId) -> Option<usize> {
        match self.find_leaf(pane_id) {
            Some(PaneNode::Leaf { tabs, .. }) => Some(tabs.len()),
            _ => None,
        }
    }

    fn remove_tab_without_pruning(&mut self, pane_id: PaneId, tab: &PaneTab) {
        if let Some(PaneNode::Leaf { tabs, active, .. }) = self.find_leaf_mut(pane_id)
            && let Some(pos) = tabs.iter().position(|item| item == tab)
        {
            tabs.remove(pos);
            if active.as_ref() == Some(tab) {
                *active = if tabs.is_empty() {
                    None
                } else {
                    let next_idx = pos.min(tabs.len() - 1);
                    Some(tabs[next_idx].clone())
                };
            }
        }
    }

    fn prune_empty(&mut self) {
        let Some(root) = self.root.take() else {
            self.focused = None;
            return;
        };
        self.root = normalize_node(root);
        let valid_focus = self.focused.is_some_and(|id| self.find_leaf(id).is_some());
        if !valid_focus {
            self.focused = self.pane_ids().into_iter().next();
        }
    }

    fn find_pane_with_tab(&self, tab: &PaneTab) -> Option<PaneId> {
        self.root
            .as_ref()
            .and_then(|node| find_tab_in_node(node, tab))
    }

    fn find_leaf(&self, pane_id: PaneId) -> Option<&PaneNode> {
        self.root
            .as_ref()
            .and_then(|node| find_leaf_ref(node, pane_id))
    }

    fn find_leaf_mut(&mut self, pane_id: PaneId) -> Option<&mut PaneNode> {
        self.root
            .as_mut()
            .and_then(|node| find_leaf_mut_ref(node, pane_id))
    }
}

fn collect_leaf_ids(node: &PaneNode, out: &mut Vec<PaneId>) {
    match node {
        PaneNode::Leaf { id, .. } => out.push(*id),
        PaneNode::Split { children, .. } => {
            for child in children {
                collect_leaf_ids(child, out);
            }
        }
    }
}

fn find_tab_in_node(node: &PaneNode, tab: &PaneTab) -> Option<PaneId> {
    match node {
        PaneNode::Leaf { id, tabs, .. } => tabs.contains(tab).then_some(*id),
        PaneNode::Split { children, .. } => children
            .iter()
            .find_map(|child| find_tab_in_node(child, tab)),
    }
}

fn find_leaf_ref(node: &PaneNode, target: PaneId) -> Option<&PaneNode> {
    match node {
        PaneNode::Leaf { id, .. } if *id == target => Some(node),
        PaneNode::Leaf { .. } => None,
        PaneNode::Split { children, .. } => children
            .iter()
            .find_map(|child| find_leaf_ref(child, target)),
    }
}

fn find_leaf_mut_ref(node: &mut PaneNode, target: PaneId) -> Option<&mut PaneNode> {
    match node {
        PaneNode::Leaf { id, .. } if *id == target => Some(node),
        PaneNode::Leaf { .. } => None,
        PaneNode::Split { children, .. } => children
            .iter_mut()
            .find_map(|child| find_leaf_mut_ref(child, target)),
    }
}

fn strip_tabs_where(node: &mut PaneNode, predicate: &dyn Fn(&PaneTab) -> bool) {
    match node {
        PaneNode::Leaf { tabs, active, .. } => {
            tabs.retain(|tab| !predicate(tab));
            if active.as_ref().is_some_and(predicate) {
                *active = tabs.last().cloned();
            }
        }
        PaneNode::Split { children, .. } => {
            for child in children {
                strip_tabs_where(child, predicate);
            }
        }
    }
}

fn normalize_node(node: PaneNode) -> Option<PaneNode> {
    match node {
        PaneNode::Leaf { tabs, .. } if tabs.is_empty() => None,
        leaf @ PaneNode::Leaf { .. } => Some(leaf),
        PaneNode::Split { id, axis, children } => {
            let mut normalized = Vec::with_capacity(children.len());
            for child in children {
                if let Some(clean) = normalize_node(child) {
                    // Flatten nested splits that share the same axis.
                    match clean {
                        PaneNode::Split {
                            axis: child_axis,
                            children: grand_children,
                            ..
                        } if child_axis == axis => {
                            normalized.extend(grand_children);
                        }
                        other => normalized.push(other),
                    }
                }
            }
            match normalized.len() {
                0 => None,
                1 => normalized.into_iter().next(),
                _ => Some(PaneNode::Split {
                    id,
                    axis,
                    children: normalized,
                }),
            }
        }
    }
}

fn insert_split_node(
    node: &mut PaneNode,
    target_pane: PaneId,
    axis: SplitAxis,
    insert_before: bool,
    new_leaf: PaneNode,
    split_id: PaneId,
) -> bool {
    match node {
        PaneNode::Leaf { id, .. } if *id == target_pane => {
            let placeholder = PaneNode::Leaf {
                id: PaneId(0),
                tabs: Vec::new(),
                active: None,
            };
            let existing = std::mem::replace(node, placeholder);
            let children = if insert_before {
                vec![new_leaf, existing]
            } else {
                vec![existing, new_leaf]
            };
            *node = PaneNode::Split {
                id: split_id,
                axis,
                children,
            };
            true
        }
        PaneNode::Leaf { .. } => false,
        PaneNode::Split {
            axis: split_axis,
            children,
            ..
        } => {
            for idx in 0..children.len() {
                if matches!(&children[idx], PaneNode::Leaf { id, .. } if *id == target_pane)
                    && *split_axis == axis
                {
                    let insert_idx = if insert_before { idx } else { idx + 1 };
                    children.insert(insert_idx, new_leaf);
                    return true;
                }
                if insert_split_node(
                    &mut children[idx],
                    target_pane,
                    axis,
                    insert_before,
                    new_leaf.clone(),
                    split_id,
                ) {
                    return true;
                }
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(name: &str) -> PaneTab {
        PaneTab::Document(DocumentId::new(name))
    }

    #[test]
    fn opens_splits_and_collapses_empty_panes() {
        let mut tree = PaneTree::new();
        let p1 = tree.open_tab(doc("a.md"));
        tree.open_tab_in_pane(p1, doc("b.typ"));
        assert_eq!(tree.pane_ids(), vec![p1]);

        let p2 = tree.drop_tab(p1, doc("b.typ"), p1, DropPlacement::Right, None);
        assert_ne!(p1, p2);
        assert_eq!(tree.pane_ids(), vec![p1, p2]);
        assert_eq!(tree.focused(), Some(p2));

        let p3 = tree.drop_tab(p2, doc("b.typ"), p1, DropPlacement::Bottom, None);
        assert_eq!(tree.pane_ids(), vec![p1, p3]);

        tree.close_tab(p3, &doc("b.typ"));
        assert_eq!(tree.pane_ids(), vec![p1]);
        assert_eq!(tree.focused(), Some(p1));
    }

    #[test]
    fn prevents_self_split_when_pane_has_single_tab() {
        let mut tree = PaneTree::new();
        let p1 = tree.open_tab(doc("only.md"));
        let result = tree.drop_tab(p1, doc("only.md"), p1, DropPlacement::Left, None);
        assert_eq!(result, p1);
        assert_eq!(tree.pane_ids(), vec![p1]);
    }

    #[test]
    fn split_active_duplicates_when_single_tab_and_moves_when_multiple() {
        let mut tree = PaneTree::new();
        let p1 = tree.open_tab(doc("a.md"));
        let Some(p2) = tree.split_active(p1, SplitAxis::Horizontal) else {
            panic!("single tab should clone into split");
        };
        assert_eq!(tree.pane_ids(), vec![p1, p2]);
        assert_eq!(tree.active_tab_of(p1), Some(&doc("a.md")));
        assert_eq!(tree.active_tab_of(p2), Some(&doc("a.md")));

        tree.open_tab_in_pane(p2, doc("b.typ"));
        let Some(p3) = tree.split_active(p2, SplitAxis::Vertical) else {
            panic!("multi-tab should move active tab");
        };
        assert_eq!(tree.pane_ids().len(), 3);
        assert_eq!(tree.active_tab_of(p2), Some(&doc("a.md")));
        assert_eq!(tree.active_tab_of(p3), Some(&doc("b.typ")));
    }

    #[test]
    fn removes_preview_tabs_and_prunes_preview_only_panes() {
        let mut tree = PaneTree::new();
        let p1 = tree.open_tab(doc("a.md"));
        let preview = PaneTab::Preview(DocumentId::new("a.md"));
        tree.open_tab_in_pane(p1, preview.clone());
        let p2 = tree.drop_tab(p1, preview, p1, DropPlacement::Right, None);
        assert_eq!(tree.pane_ids(), vec![p1, p2]);

        tree.remove_preview_tabs();
        assert_eq!(tree.pane_ids(), vec![p1]);
    }
}
