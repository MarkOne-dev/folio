use super::{PaneId, PaneNode, PaneTab, SplitAxis};

pub(super) fn collect_leaf_ids(node: &PaneNode, out: &mut Vec<PaneId>) {
    match node {
        PaneNode::Leaf { id, .. } => out.push(*id),
        PaneNode::Split { children, .. } => {
            for child in children {
                collect_leaf_ids(child, out);
            }
        }
    }
}

pub(super) fn find_tab_in_node(node: &PaneNode, tab: &PaneTab) -> Option<PaneId> {
    match node {
        PaneNode::Leaf { id, tabs, .. } => tabs.contains(tab).then_some(*id),
        PaneNode::Split { children, .. } => children
            .iter()
            .find_map(|child| find_tab_in_node(child, tab)),
    }
}

pub(super) fn find_leaf_ref(node: &PaneNode, target: PaneId) -> Option<&PaneNode> {
    match node {
        PaneNode::Leaf { id, .. } if *id == target => Some(node),
        PaneNode::Leaf { .. } => None,
        PaneNode::Split { children, .. } => children
            .iter()
            .find_map(|child| find_leaf_ref(child, target)),
    }
}

pub(super) fn find_leaf_mut_ref(node: &mut PaneNode, target: PaneId) -> Option<&mut PaneNode> {
    match node {
        PaneNode::Leaf { id, .. } if *id == target => Some(node),
        PaneNode::Leaf { .. } => None,
        PaneNode::Split { children, .. } => children
            .iter_mut()
            .find_map(|child| find_leaf_mut_ref(child, target)),
    }
}

pub(super) fn strip_tabs_where(node: &mut PaneNode, predicate: &dyn Fn(&PaneTab) -> bool) {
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

pub(super) fn normalize_node(node: PaneNode) -> Option<PaneNode> {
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

pub(super) fn insert_split_node(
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

