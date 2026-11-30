//! Graph view: the notes of the vault as nodes and their links as edges,
//! laid out by a force simulation. The local graph shows the notes within
//! two links of the current one.

use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::Editor;
use super::link_index::{LinkIndex, link_index};
use crate::i18n::I18nManager;
use crate::theme::Theme;

/// Notes shown at most; the best connected are kept.
const MAX_NODES: usize = 5000;
/// Links followed from the current note in the local graph.
const LOCAL_DEPTH: usize = 2;
/// Up to this many notes every label is shown.
const ALL_LABELS_UP_TO: usize = 80;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GraphNode {
    pub(crate) path: PathBuf,
    pub(crate) name: String,
    /// Number of notes linked with this one.
    pub(crate) degree: usize,
}

/// Nodes, edges between node indices, and a position in 0..1 per node.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct GraphView {
    pub(crate) nodes: Vec<GraphNode>,
    pub(crate) edges: Vec<(usize, usize)>,
    pub(crate) positions: Vec<(f32, f32)>,
}

/// The notes and links to draw: all notes, or those within
/// [`LOCAL_DEPTH`] links of `center`.
pub(crate) fn graph_view(index: &LinkIndex, center: Option<&PathBuf>, local: bool) -> GraphView {
    let mut files = index.targets().files().cloned().collect::<Vec<_>>();
    files.sort();
    let mut neighbors = HashMap::<PathBuf, HashSet<PathBuf>>::new();
    for file in &files {
        for target in index.outgoing(file) {
            if target != file {
                neighbors
                    .entry(file.clone())
                    .or_default()
                    .insert(target.clone());
                neighbors
                    .entry(target.clone())
                    .or_default()
                    .insert(file.clone());
            }
        }
    }
    let degree = |path: &PathBuf| neighbors.get(path).map_or(0, HashSet::len);

    let mut chosen = match (local, center) {
        (true, Some(center)) => {
            let mut seen = HashSet::from([center.clone()]);
            let mut order = vec![center.clone()];
            let mut queue = VecDeque::from([(center.clone(), 0)]);
            while let Some((path, depth)) = queue.pop_front() {
                if depth == LOCAL_DEPTH {
                    continue;
                }
                let mut next = neighbors
                    .get(&path)
                    .map(|set| set.iter().cloned().collect::<Vec<_>>())
                    .unwrap_or_default();
                next.sort();
                for neighbor in next {
                    if seen.insert(neighbor.clone()) {
                        order.push(neighbor.clone());
                        queue.push_back((neighbor, depth + 1));
                    }
                }
            }
            order
        }
        _ => files,
    };
    if chosen.len() > MAX_NODES {
        // Keep the current note, then the best connected.
        chosen.sort_by(|left, right| {
            let is_center = |path: &PathBuf| center == Some(path);
            is_center(right)
                .cmp(&is_center(left))
                .then(degree(right).cmp(&degree(left)))
                .then(left.cmp(right))
        });
        chosen.truncate(MAX_NODES);
        chosen.sort();
    }

    let position = chosen
        .iter()
        .enumerate()
        .map(|(index, path)| (path.clone(), index))
        .collect::<HashMap<_, _>>();
    let mut edges = Vec::new();
    for (index, path) in chosen.iter().enumerate() {
        if let Some(set) = neighbors.get(path) {
            for neighbor in set {
                if let Some(&other) = position.get(neighbor)
                    && index < other
                {
                    edges.push((index, other));
                }
            }
        }
    }
    edges.sort();
    let nodes = chosen
        .iter()
        .map(|path| GraphNode {
            path: path.clone(),
            name: index.targets().link_name(path),
            degree: degree(path),
        })
        .collect::<Vec<_>>();
    let positions = layout(nodes.len(), &edges);
    GraphView {
        nodes,
        edges,
        positions,
    }
}

/// Pull towards the middle, times the node spacing `k`. The repulsion of
/// all other nodes adds up to about `1 / distance` (as `count * k² = 1`), so
/// an unlinked note settles at `sqrt(k / GRAVITY)` from the middle: near the
/// crowd in a big graph, apart from the linked notes in a small one. A weak
/// pull sent unlinked notes far out, and scaling to them squeezed the linked
/// notes into a small blob.
const GRAVITY: f32 = 0.4;

/// Fruchterman–Reingold layout, scaled to fill 0..1 on both axes.
pub(crate) fn layout(count: usize, edges: &[(usize, usize)]) -> Vec<(f32, f32)> {
    if count == 0 {
        return Vec::new();
    }
    if count == 1 {
        return vec![(0.5, 0.5)];
    }
    // A sunflower spiral as a deterministic start.
    let mut positions = (0..count)
        .map(|index| {
            let radius = ((index as f32 + 0.5) / count as f32).sqrt() * 0.5;
            let angle = index as f32 * 2.399_963;
            (0.5 + radius * angle.cos(), 0.5 + radius * angle.sin())
        })
        .collect::<Vec<_>>();
    let k = (1.0 / count as f32).sqrt();
    let iterations = 300;
    let mut temperature = 0.1_f32;
    let cooling = temperature / iterations as f32;
    let mut displacement = vec![(0.0_f32, 0.0_f32); count];
    let mut pending = Vec::new();
    for _ in 0..iterations {
        displacement
            .iter_mut()
            .for_each(|delta| *delta = (0.0, 0.0));
        let tree = QuadTree::new(&positions);
        for (index, delta) in displacement.iter_mut().enumerate() {
            *delta = tree.repulsion(index, positions[index], k * k, &mut pending);
        }
        for &(left, right) in edges {
            let dx = positions[left].0 - positions[right].0;
            let dy = positions[left].1 - positions[right].1;
            let distance = (dx * dx + dy * dy).sqrt().max(0.001);
            let force = distance * distance / k;
            let (fx, fy) = (dx / distance * force, dy / distance * force);
            displacement[left].0 -= fx;
            displacement[left].1 -= fy;
            displacement[right].0 += fx;
            displacement[right].1 += fy;
        }
        for (position, delta) in positions.iter_mut().zip(&displacement) {
            // A pull to the middle keeps unlinked notes from drifting off.
            let delta = (
                delta.0 - (position.0 - 0.5) * GRAVITY / k,
                delta.1 - (position.1 - 0.5) * GRAVITY / k,
            );
            let length = (delta.0 * delta.0 + delta.1 * delta.1).sqrt().max(0.0001);
            let step = length.min(temperature);
            position.0 += delta.0 / length * step;
            position.1 += delta.1 / length * step;
        }
        temperature = (temperature - cooling).max(0.002);
    }

    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in &positions {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    let scale = |value: f32, min: f32, max: f32| {
        if max - min < 1e-6 {
            0.5
        } else {
            (value - min) / (max - min)
        }
    };
    positions
        .into_iter()
        .map(|(x, y)| (scale(x, min_x, max_x), scale(y, min_y, max_y)))
        .collect()
}

/// Opening angle of the Barnes–Hut approximation: a cell whose size is
/// less than this share of its distance pushes as one body. Larger is faster
/// and coarser; d3-force (Obsidian's graph) uses 0.9.
const THETA: f32 = 0.9;

/// A quadtree over the node positions for the Barnes–Hut approximation of
/// the repulsion: far-away groups of nodes push as one body at their centre
/// of mass, so a step costs about `n log n` instead of `n²`.
struct QuadTree {
    cells: Vec<QuadCell>,
}

struct QuadCell {
    /// Centre of mass and number of nodes in the cell.
    mass_x: f32,
    mass_y: f32,
    mass: f32,
    /// Edge length of the cell.
    size: f32,
    /// The node of a cell holding exactly one.
    node: Option<usize>,
    /// Indices of the sub-cells, [`NO_CELL`] where empty; all of them for a
    /// leaf.
    children: [u32; 4],
}

const NO_CELL: u32 = u32::MAX;

impl QuadTree {
    /// Cells deeper than this hold all their (nearly coinciding) nodes.
    const MAX_DEPTH: usize = 24;

    fn new(positions: &[(f32, f32)]) -> Self {
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &(x, y) in positions {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let size = (max_x - min_x).max(max_y - min_y).max(1e-6);
        let mut tree = Self {
            cells: Vec::with_capacity(positions.len() * 2),
        };
        let mut nodes = (0..positions.len()).collect::<Vec<_>>();
        let mut scratch = vec![0; positions.len()];
        tree.insert(positions, &mut nodes, &mut scratch, (min_x, min_y), size, 0);
        tree
    }

    /// Adds the cell holding `nodes` within the square at `origin` and
    /// returns its index. `scratch` is as long as `nodes`.
    fn insert(
        &mut self,
        positions: &[(f32, f32)],
        nodes: &mut [usize],
        scratch: &mut [usize],
        origin: (f32, f32),
        size: f32,
        depth: usize,
    ) -> u32 {
        let mass = nodes.len() as f32;
        let (sum_x, sum_y) = nodes.iter().fold((0.0, 0.0), |(x, y), &node| {
            (x + positions[node].0, y + positions[node].1)
        });
        let cell = self.cells.len();
        self.cells.push(QuadCell {
            mass_x: sum_x / mass,
            mass_y: sum_y / mass,
            mass,
            size,
            node: (nodes.len() == 1).then(|| nodes[0]),
            children: [NO_CELL; 4],
        });
        if nodes.len() == 1 || depth >= Self::MAX_DEPTH {
            return cell as u32;
        }
        // Group the nodes by quadrant (a counting sort through `scratch`).
        let half = size / 2.0;
        let quadrant = |node: usize| {
            let (x, y) = positions[node];
            usize::from(x >= origin.0 + half) + 2 * usize::from(y >= origin.1 + half)
        };
        let mut counts = [0; 4];
        for &node in nodes.iter() {
            counts[quadrant(node)] += 1;
        }
        let mut starts = [0, counts[0], counts[0] + counts[1], 0];
        starts[3] = starts[2] + counts[2];
        let mut next = starts;
        for &node in nodes.iter() {
            let part = quadrant(node);
            scratch[next[part]] = node;
            next[part] += 1;
        }
        nodes.copy_from_slice(scratch);
        for part in 0..4 {
            let range = starts[part]..starts[part] + counts[part];
            if range.is_empty() {
                continue;
            }
            let child_origin = (
                origin.0 + half * (part % 2) as f32,
                origin.1 + half * (part / 2) as f32,
            );
            let child = self.insert(
                positions,
                &mut nodes[range.clone()],
                &mut scratch[range],
                child_origin,
                half,
                depth + 1,
            );
            self.cells[cell].children[part] = child;
        }
        cell as u32
    }

    /// The push of all other nodes on `node` at `position`, each with
    /// strength `strength / distance`. `pending` is reused between calls.
    fn repulsion(
        &self,
        node: usize,
        position: (f32, f32),
        strength: f32,
        pending: &mut Vec<u32>,
    ) -> (f32, f32) {
        let mut force = (0.0, 0.0);
        pending.clear();
        pending.push(0);
        while let Some(index) = pending.pop() {
            let cell = &self.cells[index as usize];
            if cell.node == Some(node) {
                continue;
            }
            let dx = position.0 - cell.mass_x;
            let dy = position.1 - cell.mass_y;
            let distance = (dx * dx + dy * dy).sqrt();
            let leaf = cell.children == [NO_CELL; 4];
            if cell.node.is_none() && leaf && distance < 1e-4 {
                // A cell of coinciding nodes, among them this one.
                continue;
            }
            let distance = distance.max(0.001);
            if leaf || cell.size / distance < THETA {
                let push = cell.mass * strength / distance;
                force.0 += dx / distance * push;
                force.1 += dy / distance * push;
            } else {
                pending.extend(
                    cell.children
                        .iter()
                        .copied()
                        .filter(|&child| child != NO_CELL),
                );
            }
        }
        force
    }
}

/// The open graph overlay.
pub(crate) struct GraphState {
    local: bool,
    /// The index and centre the view was computed for.
    source: Option<(Arc<LinkIndex>, Option<PathBuf>, bool)>,
    view: Option<Arc<GraphView>>,
    hovered: Option<usize>,
    /// Where the graph was painted last, to find the node under the mouse.
    canvas_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Holds the keyboard focus while the graph is open (see `on_show_graph`).
    pub(super) focus: FocusHandle,
    _task: Option<Task<()>>,
}

impl Editor {
    pub(super) fn on_show_graph(
        &mut self,
        _: &crate::components::ShowGraph,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.close_graph(cx) {
            return;
        }
        let focus = cx.focus_handle();
        // The graph covers the document and takes the keyboard focus from
        // the block below: typing no longer edits it unseen, and its caret
        // stops blinking (each blink repainted the whole graph). Escape and
        // the graph shortcut still reach the editor through the overlay.
        window.focus(&focus, cx);
        self.graph = Some(GraphState {
            local: self.file_path.is_some(),
            source: None,
            view: None,
            hovered: None,
            canvas_bounds: Rc::default(),
            focus,
            _task: None,
        });
        cx.notify();
    }

    pub(super) fn close_graph(&mut self, cx: &mut Context<Self>) -> bool {
        if self.graph.take().is_some() {
            // Give focus back to the block that had it before the graph.
            if let Some(active) = self.active_entity_id {
                self.focus_block(active);
            }
            cx.notify();
            true
        } else {
            false
        }
    }

    fn set_graph_local(&mut self, local: bool, cx: &mut Context<Self>) {
        if let Some(graph) = self.graph.as_mut()
            && graph.local != local
        {
            graph.local = local;
            graph.hovered = None;
            cx.notify();
        }
    }

    /// Lays the graph out again in the background when the index, the
    /// current note or the local/global choice changed.
    pub(super) fn sync_graph(&mut self, cx: &mut Context<Self>) {
        if self.graph.is_none() {
            return;
        }
        let Some(root) = self.link_root() else {
            return;
        };
        let Some(index) = link_index(&root, true, cx) else {
            return;
        };
        let center = self
            .file_path
            .as_ref()
            .map(|path| path.canonicalize().unwrap_or_else(|_| path.clone()));
        let Some(graph) = self.graph.as_mut() else {
            return;
        };
        let unchanged = graph
            .source
            .as_ref()
            .is_some_and(|(known, known_center, local)| {
                Arc::ptr_eq(known, &index) && *known_center == center && *local == graph.local
            });
        if unchanged {
            return;
        }
        graph.source = Some((index.clone(), center.clone(), graph.local));
        let local = graph.local;
        let build = cx
            .background_executor()
            .spawn(async move { graph_view(&index, center.as_ref(), local) });
        graph._task = Some(cx.spawn(async move |this, cx| {
            let view = build.await;
            let _ = this.update(cx, |editor, cx| {
                if let Some(graph) = editor.graph.as_mut() {
                    graph.view = Some(Arc::new(view));
                    graph.hovered = None;
                    cx.notify();
                }
            });
        }));
    }

    pub(super) fn render_graph(
        &self,
        theme: &Theme,
        top: Pixels,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let graph = self.graph.as_ref()?;
        let c = &theme.colors;
        let d = &theme.dimensions;
        let t = &theme.typography;
        let strings = cx.global::<I18nManager>().strings().clone();
        let current = self
            .file_path
            .as_ref()
            .map(|path| path.canonicalize().unwrap_or_else(|_| path.clone()));

        let toggle = |id: &'static str, label: String, active: bool, local: bool| {
            div()
                .id(id)
                .px(px(10.0))
                .py(px(2.0))
                .rounded(px(d.menu_item_radius))
                .cursor_pointer()
                .text_color(if active {
                    c.text_default
                } else {
                    c.text_placeholder
                })
                .when(active, |button| button.bg(c.dialog_secondary_button_bg))
                .hover(|button| button.bg(c.dialog_secondary_button_hover))
                .on_click(cx.listener(move |this, _, _, cx| this.set_graph_local(local, cx)))
                .child(label)
        };
        let header = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.dialog_title)
                    .child(strings.graph_title.clone()),
            )
            .when(self.file_path.is_some(), |header| {
                header.child(toggle(
                    "graph-local",
                    strings.graph_local.clone(),
                    graph.local,
                    true,
                ))
            })
            .child(toggle(
                "graph-all",
                strings.graph_all.clone(),
                !graph.local || self.file_path.is_none(),
                false,
            ))
            .child(
                div()
                    .id("graph-close")
                    .px(px(8.0))
                    .cursor_pointer()
                    .text_color(c.text_placeholder)
                    .hover(|button| button.text_color(c.text_default))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_graph(cx);
                    }))
                    .child("✕"),
            );

        let body = match graph.view.as_ref() {
            None => div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(c.text_placeholder)
                .child(strings.query_loading.clone())
                .into_any_element(),
            Some(view) if view.nodes.is_empty() => div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(c.text_placeholder)
                .child(strings.graph_empty.clone())
                .into_any_element(),
            Some(view) => self.render_graph_canvas(view.clone(), graph.hovered, current, theme, cx),
        };

        Some(
            div()
                .track_focus(&graph.focus)
                .id("graph-overlay")
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom_0()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.close_graph(cx);
                    }),
                )
                .child(
                    div()
                        .id("graph-panel")
                        .absolute()
                        .top(top + px(12.0))
                        .bottom(px(12.0))
                        .left(px(24.0))
                        .right(px(24.0))
                        .p(px(10.0))
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .bg(c.dialog_surface)
                        .border(px(d.dialog_border_width))
                        .border_color(c.dialog_border)
                        .rounded(px(d.menu_panel_radius))
                        .shadow_lg()
                        .text_size(px(t.dialog_body_size))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(header)
                        .child(body),
                )
                .into_any_element(),
        )
    }

    fn render_graph_canvas(
        &self,
        view: Arc<GraphView>,
        hovered: Option<usize>,
        current: Option<PathBuf>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = &theme.colors;
        let t = &theme.typography;
        let linked = hovered
            .map(|node| {
                view.edges
                    .iter()
                    .filter_map(|&(left, right)| {
                        (left == node)
                            .then_some(right)
                            .or((right == node).then_some(left))
                    })
                    .collect::<HashSet<_>>()
            })
            .unwrap_or_default();
        let current_node = view
            .nodes
            .iter()
            .position(|node| current.as_ref() == Some(&node.path));
        let canvas_bounds = self
            .graph
            .as_ref()
            .map(|graph| graph.canvas_bounds.clone())
            .unwrap_or_default();

        // Edges and dots are painted in one element: thousands of nodes stay
        // cheap. Only the few labels are elements of their own.
        let paint_view = view.clone();
        let paint_linked = linked.clone();
        let store_bounds = canvas_bounds.clone();
        let edge_color = c.table_border;
        let highlight = c.text_link;
        let dot_color = c.text_placeholder;
        let ring_color = c.text_default;
        let painted = canvas(
            move |bounds, _, _| store_bounds.set(Some(bounds)),
            move |bounds, _, window, _| {
                let view = &paint_view;
                for (lit, color, width) in [(false, edge_color, 1.0), (true, highlight, 1.5)] {
                    let mut builder = PathBuilder::stroke(px(width));
                    let mut any = false;
                    for &(left, right) in &view.edges {
                        let touches = hovered.is_some_and(|node| node == left || node == right);
                        if touches != lit {
                            continue;
                        }
                        builder.move_to(graph_point(bounds, view.positions[left]));
                        builder.line_to(graph_point(bounds, view.positions[right]));
                        any = true;
                    }
                    if any && let Ok(path) = builder.build() {
                        window.paint_path(path, color);
                    }
                }
                let scale = dot_scale(view.nodes.len());
                for (index, node) in view.nodes.iter().enumerate() {
                    let size = dot_size(node.degree, scale);
                    let centre = graph_point(bounds, view.positions[index]);
                    let is_current = current_node == Some(index);
                    let lit = hovered == Some(index) || paint_linked.contains(&index);
                    if is_current {
                        let ring = size + 4.0;
                        window.paint_quad(
                            fill(dot_bounds(centre, ring), ring_color).corner_radii(px(ring / 2.0)),
                        );
                    }
                    let color = if is_current || lit {
                        highlight
                    } else {
                        dot_color
                    };
                    window.paint_quad(
                        fill(dot_bounds(centre, size), color).corner_radii(px(size / 2.0)),
                    );
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let mut by_degree = (0..view.nodes.len()).collect::<Vec<_>>();
        by_degree.sort_by(|left, right| view.nodes[*right].degree.cmp(&view.nodes[*left].degree));
        let labelled = by_degree.into_iter().take(15).collect::<HashSet<_>>();
        let all_labels = view.nodes.len() <= ALL_LABELS_UP_TO;
        let scale = dot_scale(view.nodes.len());
        let labels = view
            .nodes
            .iter()
            .enumerate()
            .filter(|(index, _)| {
                all_labels
                    || current_node == Some(*index)
                    || hovered == Some(*index)
                    || linked.contains(index)
                    || labelled.contains(index)
            })
            .map(|(index, node)| {
                let size = dot_size(node.degree, scale);
                let (x, y) = view.positions[index];
                let lit = current_node == Some(index)
                    || hovered == Some(index)
                    || linked.contains(&index);
                div()
                    .absolute()
                    .left(relative(x))
                    .top(relative(y))
                    .ml(px(-60.0))
                    .mt(px(size / 2.0 + 2.0))
                    .w(px(120.0))
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .max_w(px(120.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(t.dialog_body_size * 0.8))
                            .text_color(if lit {
                                c.text_default
                            } else {
                                c.text_placeholder
                            })
                            .child(SharedString::from(node.name.clone())),
                    )
            })
            .collect::<Vec<_>>();

        let hover_view = view.clone();
        let hover_bounds = canvas_bounds.clone();
        div()
            .id("graph-canvas")
            .flex_1()
            .relative()
            .overflow_hidden()
            .when(hovered.is_some(), |canvas| canvas.cursor_pointer())
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                let next = hover_bounds
                    .get()
                    .and_then(|bounds| node_at(&hover_view, bounds, event.position));
                if let Some(graph) = this.graph.as_mut()
                    && graph.hovered != next
                {
                    graph.hovered = next;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                let Some(path) = this
                    .graph
                    .as_ref()
                    .and_then(|graph| graph.hovered)
                    .and_then(|index| view.nodes.get(index))
                    .map(|node| node.path.clone())
                else {
                    return;
                };
                this.close_graph(cx);
                this.open_path_and_reveal(path, None, window, cx);
            }))
            .child(painted)
            .child(
                // Inset by the canvas padding so relative positions match.
                div()
                    .absolute()
                    .top(px(GRAPH_PADDING))
                    .bottom(px(GRAPH_PADDING))
                    .left(px(GRAPH_PADDING))
                    .right(px(GRAPH_PADDING))
                    .children(labels),
            )
            .into_any_element()
    }
}

/// Space around the nodes inside the graph panel.
const GRAPH_PADDING: f32 = 36.0;

/// Where `position` (0..1 on both axes) lies within `bounds`.
fn graph_point(bounds: Bounds<Pixels>, (x, y): (f32, f32)) -> Point<Pixels> {
    let width = (bounds.size.width - px(GRAPH_PADDING * 2.0)).max(px(1.0));
    let height = (bounds.size.height - px(GRAPH_PADDING * 2.0)).max(px(1.0));
    point(
        bounds.origin.x + px(GRAPH_PADDING) + width * x,
        bounds.origin.y + px(GRAPH_PADDING) + height * y,
    )
}

/// Smaller dots when there are many, so the graph does not turn into one
/// grey area.
fn dot_scale(count: usize) -> f32 {
    (400.0 / count.max(1) as f32).sqrt().clamp(0.45, 1.0)
}

/// Diameter of a node's dot: better linked notes are bigger.
fn dot_size(degree: usize, scale: f32) -> f32 {
    (6.0 + (degree as f32).sqrt() * 3.0).min(20.0) * scale
}

fn dot_bounds(centre: Point<Pixels>, size: f32) -> Bounds<Pixels> {
    Bounds::new(
        point(centre.x - px(size / 2.0), centre.y - px(size / 2.0)),
        gpui::size(px(size), px(size)),
    )
}

/// The node under `position`, if any: the nearest one whose dot (with a few
/// pixels to spare) contains it.
fn node_at(view: &GraphView, bounds: Bounds<Pixels>, position: Point<Pixels>) -> Option<usize> {
    let scale = dot_scale(view.nodes.len());
    view.nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            let centre = graph_point(bounds, view.positions[index]);
            let dx = f32::from(position.x - centre.x);
            let dy = f32::from(position.y - centre.y);
            let distance = (dx * dx + dy * dy).sqrt();
            let reach = dot_size(node.degree, scale) / 2.0 + 4.0;
            (distance <= reach).then_some((index, distance))
        })
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(index, _)| index)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use gpui::{Bounds, point, px, size};

    use super::{GraphNode, GraphView, QuadTree, graph_view, layout, node_at};
    use crate::editor::link_index::LinkIndex;

    fn index() -> LinkIndex {
        let sources: Vec<(PathBuf, String)> = vec![
            ("/v/A.md".into(), "[[B]] [[C]]".into()),
            ("/v/B.md".into(), "[[A]] [[D]]".into()),
            ("/v/C.md".into(), String::new()),
            ("/v/D.md".into(), "[[E]]".into()),
            ("/v/E.md".into(), String::new()),
            ("/v/Lone.md".into(), String::new()),
        ];
        let files = sources.iter().map(|(path, _)| path.clone()).collect();
        LinkIndex::from_sources(Path::new("/v"), files, sources)
    }

    fn names(view: &super::GraphView) -> Vec<&str> {
        view.nodes.iter().map(|node| node.name.as_str()).collect()
    }

    #[test]
    fn global_graph_has_every_note_and_undirected_edges() {
        let view = graph_view(&index(), None, false);
        assert_eq!(names(&view), ["A", "B", "C", "D", "E", "Lone"]);
        // A–B is linked both ways but drawn once.
        assert_eq!(view.edges, [(0, 1), (0, 2), (1, 3), (3, 4)]);
        let degrees = view
            .nodes
            .iter()
            .map(|node| node.degree)
            .collect::<Vec<_>>();
        assert_eq!(degrees, [2, 2, 1, 2, 1, 0]);
    }

    #[test]
    fn local_graph_reaches_two_links() {
        let view = graph_view(&index(), Some(&PathBuf::from("/v/C.md")), true);
        // C → A (1) → B (2); D is three links away.
        assert_eq!(names(&view), ["C", "A", "B"]);
        assert_eq!(view.edges, [(0, 1), (1, 2)]);
    }

    #[test]
    fn layout_fills_the_unit_square_and_separates_nodes() {
        let positions = layout(6, &[(0, 1), (0, 2), (1, 3), (3, 4)]);
        assert_eq!(positions.len(), 6);
        assert!(
            positions
                .iter()
                .all(|&(x, y)| (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y))
        );
        for (index, a) in positions.iter().enumerate() {
            for b in &positions[index + 1..] {
                let distance = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
                assert!(distance > 0.05, "{a:?} {b:?}");
            }
        }
        // Linked notes end up closer than the unlinked one.
        let distance = |a: usize, b: usize| {
            ((positions[a].0 - positions[b].0).powi(2) + (positions[a].1 - positions[b].1).powi(2))
                .sqrt()
        };
        assert!(distance(0, 1) < distance(0, 5));
        assert_eq!(layout(1, &[]), [(0.5, 0.5)]);
        assert!(layout(0, &[]).is_empty());
    }

    #[test]
    fn unlinked_notes_do_not_squeeze_the_linked_ones() {
        let linked = 150;
        let mut edges = (0..linked)
            .flat_map(|i| [1, 7, 31].map(|step| (i, (i + step) % linked)))
            .map(|(a, b)| (a.min(b), a.max(b)))
            .collect::<Vec<_>>();
        edges.sort();
        edges.dedup();
        let positions = layout(linked + 5, &edges);
        // The middle 80 % of the linked notes spread over most of each axis.
        for axis in [|p: &(f32, f32)| p.0, |p: &(f32, f32)| p.1] {
            let mut values = positions[..linked].iter().map(axis).collect::<Vec<_>>();
            values.sort_by(f32::total_cmp);
            let spread = values[linked * 9 / 10] - values[linked / 10];
            assert!(spread > 0.4, "spread {spread}");
        }
    }

    #[test]
    fn barnes_hut_repulsion_is_close_to_the_exact_sum() {
        // A deterministic scatter of 300 points.
        let positions = (0..300)
            .map(|i| {
                let i = i as f32;
                ((i * 0.618_034).fract(), (i * 0.414_214).fract())
            })
            .collect::<Vec<_>>();
        let tree = QuadTree::new(&positions);
        let mut pending = Vec::new();
        for node in [0, 77, 299] {
            let (mut exact_x, mut exact_y) = (0.0_f32, 0.0_f32);
            for (other, &(x, y)) in positions.iter().enumerate() {
                if other == node {
                    continue;
                }
                let dx = positions[node].0 - x;
                let dy = positions[node].1 - y;
                let distance = (dx * dx + dy * dy).sqrt().max(0.001);
                exact_x += dx / distance / distance;
                exact_y += dy / distance / distance;
            }
            let (x, y) = tree.repulsion(node, positions[node], 1.0, &mut pending);
            let error = ((x - exact_x).powi(2) + (y - exact_y).powi(2)).sqrt();
            let size = (exact_x * exact_x + exact_y * exact_y).sqrt();
            assert!(
                error < 0.15 * size.max(1.0),
                "{node}: {x},{y} vs {exact_x},{exact_y}"
            );
        }
    }

    #[test]
    fn the_node_under_the_mouse_is_found() {
        let node = |name: &str| GraphNode {
            path: format!("/v/{name}.md").into(),
            name: name.into(),
            degree: 0,
        };
        let view = GraphView {
            nodes: vec![node("A"), node("B")],
            edges: Vec::new(),
            positions: vec![(0.0, 0.0), (1.0, 1.0)],
        };
        // 36 px padding on each side of a 272 px square: 0..1 maps to 36..236.
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(272.0), px(272.0)));
        assert_eq!(node_at(&view, bounds, point(px(37.0), px(35.0))), Some(0));
        assert_eq!(node_at(&view, bounds, point(px(236.0), px(238.0))), Some(1));
        assert_eq!(node_at(&view, bounds, point(px(136.0), px(136.0))), None);
    }
}
