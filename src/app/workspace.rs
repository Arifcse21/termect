//! Runtime-only workspace layouts.
//!
//! Tabs remain the flat list of terminal panes (`App::tabs`), while every
//! visible workspace owns a small layout tree referencing those pane ids.
//! This keeps SSH, SFTP, stats and logging code unchanged and lets a tab be
//! moved between workspaces without moving its process state.

use ratatui::layout::Rect;

use super::{App, Focus, Tab};

/// Minimum size of a leaf in the layout tree. The value includes the pane
/// header (when a workspace has more than one pane).
pub const MIN_PANE_WIDTH: u16 = 14;
pub const MIN_PANE_HEIGHT: u16 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitAxis {
    TopBottom,
    LeftRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropZone {
    Top,
    Bottom,
    Left,
    Right,
}

impl DropZone {
    pub fn axis(self) -> SplitAxis {
        match self {
            DropZone::Top | DropZone::Bottom => SplitAxis::TopBottom,
            DropZone::Left | DropZone::Right => SplitAxis::LeftRight,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DropZone::Top => "above",
            DropZone::Bottom => "below",
            DropZone::Left => "left",
            DropZone::Right => "right",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropPreview {
    pub tab_id: usize,
    pub zone: DropZone,
}

#[derive(Clone, Copy, Debug)]
pub struct TabDrag {
    pub workspace: usize,
    pub start_col: u16,
    pub start_row: u16,
    pub moved: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct PaneGeom {
    pub tab_id: usize,
    /// Full leaf area, including the one-line pane header when present.
    pub area: Rect,
    /// Terminal viewport (below the header).
    pub content: Rect,
    /// Pane header, only present in multi-pane workspaces.
    pub header: Option<Rect>,
}

#[derive(Clone, Copy, Debug)]
pub struct SplitGeom {
    pub id: usize,
    pub axis: SplitAxis,
    pub area: Rect,
    pub divider: Rect,
}

#[derive(Clone, Debug)]
pub struct SplitNode {
    pub id: usize,
    pub axis: SplitAxis,
    /// Fraction of the split occupied by `first`, in the range 0.0..=1.0.
    pub ratio: f32,
    pub first: Box<LayoutNode>,
    pub second: Box<LayoutNode>,
}

#[derive(Clone, Debug)]
pub enum LayoutNode {
    Leaf(usize),
    Split(Box<SplitNode>),
}

#[derive(Clone, Debug)]
pub struct Workspace {
    pub id: usize,
    pub layout: LayoutNode,
    /// Pane id that receives keyboard input and status/file-browser focus.
    pub focused: usize,
}

impl Workspace {
    pub fn new(id: usize, tab_id: usize) -> Self {
        Self {
            id,
            layout: LayoutNode::Leaf(tab_id),
            focused: tab_id,
        }
    }

    pub fn pane_count(&self) -> usize {
        self.layout.pane_count()
    }

    pub fn contains(&self, tab_id: usize) -> bool {
        self.layout.contains(tab_id)
    }

    pub fn first_pane(&self) -> usize {
        self.layout.first_pane()
    }

    pub fn pane_ids(&self) -> Vec<usize> {
        let mut out = Vec::new();
        self.layout.pane_ids(&mut out);
        out
    }

    pub fn next_pane(&self, current: usize, delta: i32) -> Option<usize> {
        let ids = self.pane_ids();
        if ids.len() < 2 {
            return None;
        }
        let cur = ids.iter().position(|id| *id == current).unwrap_or(0) as i32;
        let next = (cur + delta).rem_euclid(ids.len() as i32) as usize;
        ids.get(next).copied()
    }
}

impl LayoutNode {
    pub fn pane_count(&self) -> usize {
        match self {
            LayoutNode::Leaf(_) => 1,
            LayoutNode::Split(split) => split.first.pane_count() + split.second.pane_count(),
        }
    }

    pub fn contains(&self, tab_id: usize) -> bool {
        match self {
            LayoutNode::Leaf(id) => *id == tab_id,
            LayoutNode::Split(split) => {
                split.first.contains(tab_id) || split.second.contains(tab_id)
            }
        }
    }

    pub fn first_pane(&self) -> usize {
        match self {
            LayoutNode::Leaf(id) => *id,
            LayoutNode::Split(split) => split.first.first_pane(),
        }
    }

    pub fn pane_ids(&self, out: &mut Vec<usize>) {
        match self {
            LayoutNode::Leaf(id) => out.push(*id),
            LayoutNode::Split(split) => {
                split.first.pane_ids(out);
                split.second.pane_ids(out);
            }
        }
    }

    pub fn collect(
        &self,
        rect: Rect,
        show_headers: bool,
        panes: &mut Vec<PaneGeom>,
        splits: &mut Vec<SplitGeom>,
    ) {
        match self {
            LayoutNode::Leaf(tab_id) => {
                let (header, content) = if show_headers && rect.height >= 2 {
                    (
                        Some(Rect::new(rect.x, rect.y, rect.width, 1)),
                        Rect::new(
                            rect.x,
                            rect.y.saturating_add(1),
                            rect.width,
                            rect.height.saturating_sub(1),
                        ),
                    )
                } else {
                    (None, rect)
                };
                panes.push(PaneGeom {
                    tab_id: *tab_id,
                    area: rect,
                    content,
                    header,
                });
            }
            LayoutNode::Split(split) => {
                let (first, divider, second) = split_rects(rect, split.axis, split.ratio);
                if divider.width > 0 && divider.height > 0 {
                    splits.push(SplitGeom {
                        id: split.id,
                        axis: split.axis,
                        area: rect,
                        divider,
                    });
                }
                split.first.collect(first, show_headers, panes, splits);
                split.second.collect(second, show_headers, panes, splits);
            }
        }
    }

    pub fn find_split_mut(&mut self, id: usize) -> Option<&mut SplitNode> {
        match self {
            LayoutNode::Leaf(_) => None,
            LayoutNode::Split(split) => {
                if split.id == id {
                    Some(split.as_mut())
                } else if let Some(found) = split.first.find_split_mut(id) {
                    Some(found)
                } else {
                    split.second.find_split_mut(id)
                }
            }
        }
    }

    /// Replace `target` with a new split containing the existing pane and
    /// `new_layout` on the requested side. Returns false when the target leaf
    /// is not part of this tree.
    pub fn split_leaf(
        &mut self,
        target: usize,
        new_layout: LayoutNode,
        zone: DropZone,
        split_id: usize,
    ) -> bool {
        match self {
            LayoutNode::Leaf(id) if *id == target => {
                let old = std::mem::replace(self, LayoutNode::Leaf(0));
                let (first, second) = match zone {
                    DropZone::Top => (new_layout, old),
                    DropZone::Bottom => (old, new_layout),
                    DropZone::Left => (new_layout, old),
                    DropZone::Right => (old, new_layout),
                };
                *self = LayoutNode::Split(Box::new(SplitNode {
                    id: split_id,
                    axis: zone.axis(),
                    ratio: 0.5,
                    first: Box::new(first),
                    second: Box::new(second),
                }));
                true
            }
            LayoutNode::Leaf(_) => false,
            LayoutNode::Split(split) => {
                split
                    .first
                    .split_leaf(target, new_layout.clone(), zone, split_id)
                    || split
                        .second
                        .split_leaf(target, new_layout, zone, split_id)
            }
        }
    }

    /// Remove a leaf. The caller must ensure the tree has another leaf; this
    /// method is only used after checking `pane_count() > 1`.
    pub fn remove_leaf(&mut self, tab_id: usize) -> bool {
        let LayoutNode::Split(split) = self else {
            return false;
        };
        if let LayoutNode::Leaf(id) = split.first.as_ref() {
            if *id == tab_id {
                let second =
                    std::mem::replace(&mut split.second, Box::new(LayoutNode::Leaf(0)));
                *self = *second;
                return true;
            }
        }
        if split.first.remove_leaf(tab_id) {
            return true;
        }
        if let LayoutNode::Leaf(id) = split.second.as_ref() {
            if *id == tab_id {
                let first =
                    std::mem::replace(&mut split.first, Box::new(LayoutNode::Leaf(0)));
                *self = *first;
                return true;
            }
        }
        split.second.remove_leaf(tab_id)
    }
}

fn split_rects(rect: Rect, axis: SplitAxis, ratio: f32) -> (Rect, Rect, Rect) {
    let total = match axis {
        SplitAxis::TopBottom => rect.height.saturating_sub(1),
        SplitAxis::LeftRight => rect.width.saturating_sub(1),
    };
    if total == 0 {
        return (
            rect,
            Rect::new(rect.x, rect.y, 0, 0),
            Rect::new(rect.x, rect.y, 0, 0),
        );
    }
    let min = match axis {
        SplitAxis::TopBottom => MIN_PANE_HEIGHT,
        SplitAxis::LeftRight => MIN_PANE_WIDTH,
    }
    .min(total / 2);
    let desired = (total as f32 * ratio).round() as u16;
    let first_len = desired.clamp(min, total.saturating_sub(min));
    let second_len = total.saturating_sub(first_len);
    match axis {
        SplitAxis::TopBottom => (
            Rect::new(rect.x, rect.y, rect.width, first_len),
            Rect::new(rect.x, rect.y.saturating_add(first_len), rect.width, 1),
            Rect::new(
                rect.x,
                rect.y.saturating_add(first_len).saturating_add(1),
                rect.width,
                second_len,
            ),
        ),
        SplitAxis::LeftRight => (
            Rect::new(rect.x, rect.y, first_len, rect.height),
            Rect::new(rect.x.saturating_add(first_len), rect.y, 1, rect.height),
            Rect::new(
                rect.x.saturating_add(first_len).saturating_add(1),
                rect.y,
                second_len,
                rect.height,
            ),
        ),
    }
}

fn in_rect(rect: Rect, col: u16, row: u16) -> bool {
    rect.width > 0
        && rect.height > 0
        && col >= rect.x
        && col < rect.x.saturating_add(rect.width)
        && row >= rect.y
        && row < rect.y.saturating_add(rect.height)
}

/// Choose the nearest edge of a pane. The central third of a pane is reserved
/// as a no-drop area so small pointer movements do not unexpectedly split.
pub fn drop_zone_in_rect(rect: Rect, col: u16, row: u16) -> Option<DropZone> {
    if !in_rect(rect, col, row) || rect.width < 2 || rect.height < 2 {
        return None;
    }
    let nx = (col - rect.x) as f32 / rect.width.saturating_sub(1).max(1) as f32;
    let ny = (row - rect.y) as f32 / rect.height.saturating_sub(1).max(1) as f32;
    let candidates = [
        (DropZone::Top, ny),
        (DropZone::Bottom, 1.0 - ny),
        (DropZone::Left, nx),
        (DropZone::Right, 1.0 - nx),
    ];
    let (zone, distance) = candidates
        .into_iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    if distance <= 0.34 {
        Some(zone)
    } else {
        None
    }
}

impl App {
    pub fn workspace_index_by_id(&self, id: usize) -> Option<usize> {
        self.workspaces.iter().position(|w| w.id == id)
    }

    pub fn workspace_index_for_tab(&self, tab_id: usize) -> Option<usize> {
        self.workspaces
            .iter()
            .position(|workspace| workspace.contains(tab_id))
    }

    pub fn active_workspace_ref(&self) -> Option<&Workspace> {
        self.workspaces.get(self.active_workspace)
    }

    pub fn active_workspace_id(&self) -> Option<usize> {
        self.active_workspace_ref().map(|workspace| workspace.id)
    }

    pub fn workspace_focused_tab(&self, workspace: &Workspace) -> Option<&Tab> {
        self.tabs.iter().find(|tab| tab.id == workspace.focused)
    }

    pub fn select_workspace_index(&mut self, idx: usize) {
        let Some(workspace) = self.workspaces.get(idx) else {
            return;
        };
        let Some(tab_idx) = self.tab_index_by_id(workspace.focused) else {
            return;
        };
        self.active_workspace = idx;
        self.active = tab_idx;
        let s3_browser = self.files.as_ref().map(|f| f.is_s3()).unwrap_or(false);
        if self.focus == Focus::Files && self.tabs[tab_idx].ssh.is_none() && !s3_browser {
            self.focus = Focus::Terminal;
        }
        self.ensure_files_for_active();
    }

    pub fn select_workspace_by_id(&mut self, id: usize) {
        if let Some(idx) = self.workspace_index_by_id(id) {
            self.select_workspace_index(idx);
        }
    }

    pub fn focus_pane(&mut self, tab_id: usize) {
        let Some(ws_idx) = self.workspace_index_for_tab(tab_id) else {
            return;
        };
        let Some(tab_idx) = self.tab_index_by_id(tab_id) else {
            return;
        };
        self.workspaces[ws_idx].focused = tab_id;
        self.active_workspace = ws_idx;
        self.active = tab_idx;
        self.focus = Focus::Terminal;
        self.last_terminal_click = None;
        self.ensure_files_for_active();
    }

    pub fn focus_relative_pane(&mut self, delta: i32) {
        let Some(workspace) = self.workspaces.get(self.active_workspace) else {
            return;
        };
        let current = workspace.focused;
        let Some(next) = workspace.next_pane(current, delta) else {
            return;
        };
        self.focus_pane(next);
    }

    pub fn reconcile_active(&mut self) {
        if self.workspaces.is_empty() || self.tabs.is_empty() {
            self.active = 0;
            self.active_workspace = 0;
            return;
        }
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        }
        let active_id = self.tabs[self.active].id;
        if let Some(ws_idx) = self.workspace_index_for_tab(active_id) {
            self.active_workspace = ws_idx;
            self.workspaces[ws_idx].focused = active_id;
            return;
        }
        self.active_workspace = self.active_workspace.min(self.workspaces.len() - 1);
        let ws_idx = self.active_workspace;
        let workspace = &mut self.workspaces[ws_idx];
        if !workspace.contains(workspace.focused) {
            workspace.focused = workspace.layout.first_pane();
        }
        let focused = workspace.focused;
        self.active = self.tab_index_by_id(focused).unwrap_or(0);
    }

    pub fn workspace_geoms(
        &self,
        idx: usize,
        area: Rect,
    ) -> (Vec<PaneGeom>, Vec<SplitGeom>) {
        let mut panes = Vec::new();
        let mut splits = Vec::new();
        if let Some(workspace) = self.workspaces.get(idx) {
            workspace
                .layout
                .collect(area, workspace.pane_count() > 1, &mut panes, &mut splits);
        }
        (panes, splits)
    }

    pub fn pane_at(&self, col: u16, row: u16) -> Option<usize> {
        if let Some(geom) = self
            .pane_geoms
            .iter()
            .find(|geom| in_rect(geom.content, col, row))
        {
            return Some(geom.tab_id);
        }
        self.active_tab()
            .filter(|tab| in_rect(tab.pane.viewport, col, row))
            .map(|tab| tab.id)
    }

    pub fn pane_geom_for(&self, tab_id: usize) -> Option<PaneGeom> {
        if let Some(geom) = self.pane_geoms.iter().find(|geom| geom.tab_id == tab_id) {
            return Some(*geom);
        }
        let ws_idx = self.workspace_index_for_tab(tab_id)?;
        let (panes, _) = self.workspace_geoms(ws_idx, self.workspace_content_rect);
        panes.into_iter().find(|geom| geom.tab_id == tab_id)
    }

    pub fn begin_tab_drag(&mut self, workspace_id: usize, col: u16, row: u16) {
        if self.workspace_index_by_id(workspace_id).is_none() {
            return;
        }
        self.tab_drag = Some(TabDrag {
            workspace: workspace_id,
            start_col: col,
            start_row: row,
            moved: false,
        });
        self.drop_preview = None;
        self.last_terminal_click = None;
        self.selected_group = None;
    }

    pub fn update_tab_drag(&mut self, col: u16, row: u16) {
        let Some(drag) = self.tab_drag.as_ref() else {
            return;
        };
        let moved = drag.moved
            || col.abs_diff(drag.start_col) >= 3
            || row.abs_diff(drag.start_row) >= 2;
        if let Some(drag) = self.tab_drag.as_mut() {
            drag.moved = moved;
        }
        if moved {
            self.drop_preview = self.drop_preview_at(col, row);
        } else {
            self.drop_preview = None;
        }
    }

    pub fn drop_preview_at(&self, col: u16, row: u16) -> Option<DropPreview> {
        let drag = self.tab_drag.as_ref()?;
        let target = self.active_workspace_ref()?;
        if target.id == drag.workspace {
            return None;
        }
        let geom = self
            .pane_geoms
            .iter()
            .find(|geom| in_rect(geom.area, col, row))?;
        if geom.content.width == 0 || geom.content.height == 0 {
            return None;
        }
        // A pane header sits at the top of the leaf. Treat a pointer over the
        // header as being on the pane's top edge instead of ignoring the drop.
        let probe_col = col.clamp(
            geom.content.x,
            geom.content.right().saturating_sub(1),
        );
        let probe_row = row.clamp(
            geom.content.y,
            geom.content.bottom().saturating_sub(1),
        );
        let zone = drop_zone_in_rect(geom.content, probe_col, probe_row)?;
        Some(DropPreview {
            tab_id: geom.tab_id,
            zone,
        })
    }

    pub fn finish_tab_drag(&mut self, col: u16, row: u16) {
        let preview = self.drop_preview_at(col, row);
        let Some(drag) = self.tab_drag.take() else {
            return;
        };
        self.drop_preview = None;
        if !drag.moved {
            self.select_workspace_by_id(drag.workspace);
            self.focus = Focus::Terminal;
            return;
        }
        let Some(preview) = preview else {
            return;
        };
        let Some(target_id) = self.active_workspace_id() else {
            return;
        };
        if target_id == drag.workspace {
            return;
        }
        match self.merge_workspace_into(drag.workspace, target_id, preview.tab_id, preview.zone) {
            Ok(()) => {
                self.focus = Focus::Terminal;
                self.toast_info(format!("Split workspace {}", preview.zone.label()));
            }
            Err(e) => self.toast_err(e),
        }
    }

    pub fn merge_workspace_into(
        &mut self,
        source_id: usize,
        target_id: usize,
        target_pane: usize,
        zone: DropZone,
    ) -> Result<(), String> {
        let Some(source_idx) = self.workspace_index_by_id(source_id) else {
            return Err("Source workspace is gone".into());
        };
        let Some(target_idx) = self.workspace_index_by_id(target_id) else {
            return Err("Target workspace is gone".into());
        };
        if source_idx == target_idx {
            return Err("Cannot split a workspace into itself".into());
        }
        if !self.workspaces[target_idx].contains(target_pane) {
            return Err("Target pane is gone".into());
        }
        let Some(geom) = self.pane_geom_for(target_pane) else {
            return Err("Cannot find the target pane".into());
        };
        let (available, needed) = match zone.axis() {
            SplitAxis::TopBottom => (
                geom.area.height,
                MIN_PANE_HEIGHT.saturating_mul(2).saturating_add(1),
            ),
            SplitAxis::LeftRight => (
                geom.area.width,
                MIN_PANE_WIDTH.saturating_mul(2).saturating_add(1),
            ),
        };
        if available < needed {
            return Err(format!(
                "Not enough space to split {} — enlarge the window or choose another pane",
                zone.label()
            ));
        }

        let source_layout = self.workspaces[source_idx].layout.clone();
        let focused = self.workspaces[source_idx].focused;
        let split_id = self.next_split_id;
        self.next_split_id = self.next_split_id.saturating_add(1);
        if !self.workspaces[target_idx]
            .layout
            .split_leaf(target_pane, source_layout, zone, split_id)
        {
            return Err("Could not split the target pane".into());
        }
        self.workspaces.remove(source_idx);
        let target_idx = self
            .workspace_index_by_id(target_id)
            .ok_or_else(|| "Target workspace is gone".to_string())?;
        self.workspaces[target_idx].focused = focused;
        self.active_workspace = target_idx;
        self.active = self.tab_index_by_id(focused).unwrap_or(0);
        self.focus = Focus::Terminal;
        self.last_terminal_click = None;
        self.ensure_files_for_active();
        Ok(())
    }

    pub fn split_active_new_local(&mut self, zone: DropZone) {
        let Some(target_workspace) = self.active_workspace_id() else {
            self.toast_err("No active workspace to split");
            return;
        };
        let Some(target_pane) = self.active_tab().map(|tab| tab.id) else {
            self.toast_err("No active pane to split");
            return;
        };
        self.open_local_tab(None);
        let Some(source_workspace) = self.active_workspace_id() else {
            return;
        };
        if source_workspace == target_workspace {
            return;
        }
        if let Err(e) =
            self.merge_workspace_into(source_workspace, target_workspace, target_pane, zone)
        {
            self.close_workspace_by_id(source_workspace);
            self.toast_err(e);
        }
    }

    pub fn begin_split_drag(&mut self, split_id: usize) {
        self.split_drag = Some(split_id);
    }

    pub fn update_split_drag(&mut self, col: u16, row: u16) {
        let Some(split_id) = self.split_drag else {
            return;
        };
        let Some(geom) = self
            .split_geoms
            .iter()
            .find(|geom| geom.id == split_id)
            .copied()
        else {
            return;
        };
        let total = match geom.axis {
            SplitAxis::TopBottom => geom.area.height.saturating_sub(1),
            SplitAxis::LeftRight => geom.area.width.saturating_sub(1),
        };
        if total == 0 {
            return;
        }
        let pos = match geom.axis {
            SplitAxis::TopBottom => row.saturating_sub(geom.area.y),
            SplitAxis::LeftRight => col.saturating_sub(geom.area.x),
        }
        .min(total);
        let min = match geom.axis {
            SplitAxis::TopBottom => MIN_PANE_HEIGHT,
            SplitAxis::LeftRight => MIN_PANE_WIDTH,
        }
        .min(total / 2);
        let ratio = (pos as f32 / total as f32).clamp(
            min as f32 / total as f32,
            1.0 - min as f32 / total as f32,
        );
        if let Some(workspace) = self.workspaces.get_mut(self.active_workspace) {
            if let Some(split) = workspace.layout.find_split_mut(split_id) {
                split.ratio = ratio;
            }
        }
    }

    pub fn finish_split_drag(&mut self) {
        self.split_drag = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(node: &LayoutNode, rect: Rect) -> (Vec<PaneGeom>, Vec<SplitGeom>) {
        let mut panes = Vec::new();
        let mut splits = Vec::new();
        node.collect(rect, true, &mut panes, &mut splits);
        (panes, splits)
    }

    #[test]
    fn split_and_remove_leaf_preserve_the_other_subtree() {
        let mut node = LayoutNode::Leaf(1);
        assert!(node.split_leaf(1, LayoutNode::Leaf(2), DropZone::Right, 7));
        assert!(node.contains(1));
        assert!(node.contains(2));
        assert_eq!(node.pane_count(), 2);

        assert!(node.split_leaf(1, LayoutNode::Leaf(3), DropZone::Bottom, 8));
        assert_eq!(node.pane_count(), 3);
        assert!(node.remove_leaf(2));
        assert!(!node.contains(2));
        assert_eq!(node.pane_count(), 2);
        assert!(node.remove_leaf(3));
        let mut ids = Vec::new();
        node.pane_ids(&mut ids);
        assert_eq!(ids, vec![1]);
        assert_eq!(node.pane_count(), 1);
        assert!(node.contains(1));
    }

    #[test]
    fn top_bottom_split_allocates_divider_and_minimum_sizes() {
        let mut node = LayoutNode::Leaf(1);
        node.split_leaf(1, LayoutNode::Leaf(2), DropZone::Bottom, 9);
        let (panes, splits) = collect(&node, Rect::new(0, 0, 80, 20));
        assert_eq!(panes.len(), 2);
        assert_eq!(splits.len(), 1);
        assert_eq!(splits[0].axis, SplitAxis::TopBottom);
        assert_eq!(splits[0].divider.height, 1);
        assert!(panes.iter().all(|p| p.content.height >= 1));
        assert_eq!(panes[0].content.y, 1); // pane header
    }

    #[test]
    fn drop_zones_use_the_nearest_edge_and_ignore_the_center() {
        let rect = Rect::new(10, 5, 40, 20);
        assert_eq!(drop_zone_in_rect(rect, 30, 6), Some(DropZone::Top));
        assert_eq!(drop_zone_in_rect(rect, 30, 24), Some(DropZone::Bottom));
        assert_eq!(drop_zone_in_rect(rect, 11, 15), Some(DropZone::Left));
        assert_eq!(drop_zone_in_rect(rect, 48, 15), Some(DropZone::Right));
        assert_eq!(drop_zone_in_rect(rect, 30, 15), None);
    }

    #[test]
    fn workspace_next_pane_cycles_in_layout_order() {
        let mut node = LayoutNode::Leaf(1);
        node.split_leaf(1, LayoutNode::Leaf(2), DropZone::Right, 1);
        node.split_leaf(2, LayoutNode::Leaf(3), DropZone::Bottom, 2);
        let workspace = Workspace {
            id: 1,
            layout: node,
            focused: 1,
        };
        assert_eq!(workspace.next_pane(1, 1), Some(2));
        assert_eq!(workspace.next_pane(3, 1), Some(1));
        assert_eq!(workspace.next_pane(1, -1), Some(3));
    }
}
