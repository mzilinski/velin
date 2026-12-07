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
use crate::components::single_line_input::{InputChanged, SingleLineInput, SingleLineOverflow};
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
    /// Top-level folder below the vault root ("" for notes at the root).
    pub(crate) folder: String,
    /// First tag of the note, for colouring by tag.
    pub(crate) tag: Option<String>,
}

/// Which notes the graph shows, like Obsidian's graph filters.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GraphFilter {
    /// Words that must all match: plain words match the note's name or
    /// path, `path:x` the path, `tag:#x` a tag (or one nested below it).
    pub(crate) query: String,
    /// Whether notes without any link are shown.
    pub(crate) show_orphans: bool,
}

impl Default for GraphFilter {
    fn default() -> Self {
        Self {
            query: String::new(),
            show_orphans: true,
        }
    }
}

impl GraphFilter {
    /// Whether the note at `path` (relative path `relative`, link name
    /// `name`, tags `tags`) matches every word of the query.
    fn matches(&self, name: &str, relative: &str, tags: &[String]) -> bool {
        let name = name.to_lowercase();
        let relative = relative.to_lowercase();
        self.query.split_whitespace().all(|word| {
            let word = word.to_lowercase();
            if let Some(tag) = word.strip_prefix("tag:") {
                let tag = tag.trim_start_matches('#');
                // Still being typed (`tag:` or `tag:#`): no filter yet,
                // rather than a graph that empties for a moment.
                if tag.is_empty() {
                    return true;
                }
                tags.iter().any(|candidate| {
                    let candidate = candidate.trim_start_matches('#').to_lowercase();
                    candidate == tag || candidate.starts_with(&format!("{tag}/"))
                })
            } else if let Some(part) = word.strip_prefix("path:") {
                relative.contains(part)
            } else {
                name.contains(&word) || relative.contains(&word)
            }
        })
    }
}

/// How the graph colours its nodes, like Obsidian's graph groups.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum GraphColoring {
    #[default]
    None,
    /// By top-level folder.
    Folder,
    /// By first tag.
    Tag,
}

impl GraphColoring {
    fn next(self) -> Self {
        match self {
            Self::None => Self::Folder,
            Self::Folder => Self::Tag,
            Self::Tag => Self::None,
        }
    }

    /// The group of `node`, if it has one under this colouring.
    fn group(self, node: &GraphNode) -> Option<&str> {
        match self {
            Self::None => None,
            Self::Folder => (!node.folder.is_empty()).then_some(node.folder.as_str()),
            Self::Tag => node.tag.as_deref(),
        }
    }
}

/// Group colours, most frequent group first; further groups stay grey.
const GROUP_COLORS: [u32; 8] = [
    0x5b8def, 0xe8833a, 0x4caf7a, 0xd65b7a, 0x9b7be0, 0xd4b13c, 0x3fb3c4, 0xb07a52,
];

/// The groups of `view` under `coloring` with their colour, most nodes
/// first, at most one per entry of [`GROUP_COLORS`].
pub(crate) fn graph_groups(
    view: &GraphView,
    coloring: GraphColoring,
) -> Vec<(String, usize, Hsla)> {
    let mut counts = HashMap::<&str, usize>::new();
    for node in &view.nodes {
        if let Some(group) = coloring.group(node) {
            *counts.entry(group).or_default() += 1;
        }
    }
    let mut groups = counts.into_iter().collect::<Vec<_>>();
    groups.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(right.0)));
    groups
        .into_iter()
        .zip(GROUP_COLORS)
        .map(|((name, count), color)| (name.to_string(), count, rgb(color).into()))
        .collect()
}

/// Nodes, edges between node indices, and a position in 0..1 per node.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct GraphView {
    pub(crate) nodes: Vec<GraphNode>,
    pub(crate) edges: Vec<(usize, usize)>,
    pub(crate) positions: Vec<(f32, f32)>,
}

/// The notes and links to draw: all notes, or those within
/// [`LOCAL_DEPTH`] links of `center`. When they are those of `previous`,
/// its layout is kept (`previous` itself is returned): reading the notes
/// again every few seconds neither moves the nodes nor costs a layout.
pub(crate) fn graph_view(
    index: &LinkIndex,
    center: Option<&PathBuf>,
    local: bool,
    filter: &GraphFilter,
    previous: Option<&Arc<GraphView>>,
) -> Arc<GraphView> {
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
    let relative = |path: &PathBuf| {
        path.strip_prefix(index.root())
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    };
    // The current note of a local graph stays, so the graph is never empty
    // just because the filter does not match it.
    chosen.retain(|path| {
        (local && center == Some(path))
            || ((filter.show_orphans || degree(path) > 0)
                && filter.matches(
                    &index.targets().link_name(path),
                    &relative(path),
                    &index.tag_names_of(path),
                ))
    });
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
        .map(|path| {
            let relative = relative(path);
            GraphNode {
                path: path.clone(),
                name: index.targets().link_name(path),
                degree: degree(path),
                folder: relative
                    .split_once('/')
                    .map(|(folder, _)| folder.to_string())
                    .unwrap_or_default(),
                tag: index.tag_names_of(path).into_iter().next(),
            }
        })
        .collect::<Vec<_>>();
    if let Some(previous) = previous
        && previous.nodes == nodes
        && previous.edges == edges
    {
        return previous.clone();
    }
    let positions = layout(nodes.len(), &edges);
    Arc::new(GraphView {
        nodes,
        edges,
        positions,
    })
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
    /// The index, centre, local choice and filter the view was computed for.
    source: Option<(Arc<LinkIndex>, Option<PathBuf>, bool, GraphFilter)>,
    /// The filter field (see [`GraphFilter`]).
    filter_input: Entity<SingleLineInput>,
    _filter_subscription: Subscription,
    /// Whether notes without links are shown.
    show_orphans: bool,
    /// How nodes are coloured.
    coloring: GraphColoring,
    view: Option<Arc<GraphView>>,
    hovered: Option<usize>,
    /// Where the graph was painted last, to find the node under the mouse.
    canvas_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Zoom and pan of the view.
    camera: Camera,
    /// Mouse position and camera offset where a pan by dragging began, and
    /// whether the mouse has moved since (then the release is no click).
    pan: Option<(Point<Pixels>, (f32, f32), bool)>,
    /// Holds the keyboard focus while the graph is open (see `on_show_graph`).
    pub(super) focus: FocusHandle,
    /// The current note and its canonical path, resolved once per note
    /// rather than on every frame (it touches the disk).
    center: Option<(PathBuf, PathBuf)>,
    /// What every frame of one view needs and that only changes with the
    /// view, the colouring or the current note.
    derived: std::cell::RefCell<Option<Rc<GraphDerived>>>,
    _task: Option<Task<()>>,
}

/// Per-view data of the canvas, computed once instead of on every pan,
/// zoom and hover frame.
struct GraphDerived {
    view: Arc<GraphView>,
    coloring: GraphColoring,
    current: Option<PathBuf>,
    groups: Vec<(String, usize, Hsla)>,
    node_colors: Vec<Option<Hsla>>,
    /// The best-linked notes, always labelled.
    labelled: HashSet<usize>,
    current_node: Option<usize>,
}

impl GraphDerived {
    fn new(view: Arc<GraphView>, coloring: GraphColoring, current: Option<PathBuf>) -> Self {
        let groups = graph_groups(&view, coloring);
        let group_color = groups
            .iter()
            .map(|(name, _, color)| (name.clone(), *color))
            .collect::<HashMap<_, _>>();
        let node_colors = view
            .nodes
            .iter()
            .map(|node| {
                coloring
                    .group(node)
                    .and_then(|group| group_color.get(group).copied())
            })
            .collect();
        let mut by_degree = (0..view.nodes.len()).collect::<Vec<_>>();
        by_degree.sort_by(|left, right| view.nodes[*right].degree.cmp(&view.nodes[*left].degree));
        let labelled = by_degree.into_iter().take(15).collect();
        let current_node = view
            .nodes
            .iter()
            .position(|node| current.as_ref() == Some(&node.path));
        Self {
            view,
            coloring,
            current,
            groups,
            node_colors,
            labelled,
            current_node,
        }
    }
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
        let placeholder = cx
            .global::<I18nManager>()
            .strings()
            .graph_filter_placeholder
            .clone();
        let filter_input = cx.new(|cx| {
            SingleLineInput::new("", placeholder, cx).with_overflow(SingleLineOverflow::Clip)
        });
        // A changed filter re-renders, and rendering lays the graph out anew.
        let filter_subscription =
            cx.subscribe(&filter_input, |_, _, _: &InputChanged, cx| cx.notify());
        self.graph = Some(GraphState {
            local: self.file_path.is_some(),
            source: None,
            filter_input,
            _filter_subscription: filter_subscription,
            show_orphans: true,
            coloring: GraphColoring::default(),
            view: None,
            hovered: None,
            canvas_bounds: Rc::default(),
            camera: Camera::default(),
            pan: None,
            focus,
            center: None,
            derived: Default::default(),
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
            graph.camera = Camera::default();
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
        let Some(graph) = self.graph.as_mut() else {
            return;
        };
        let center = match &self.file_path {
            None => {
                graph.center = None;
                None
            }
            Some(path) => match &graph.center {
                Some((known, canonical)) if known == path => Some(canonical.clone()),
                _ => {
                    let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
                    graph.center = Some((path.clone(), canonical.clone()));
                    Some(canonical)
                }
            },
        };
        let filter = GraphFilter {
            query: graph.filter_input.read(cx).value().trim().to_string(),
            show_orphans: graph.show_orphans,
        };
        let unchanged =
            graph
                .source
                .as_ref()
                .is_some_and(|(known, known_center, local, known_filter)| {
                    Arc::ptr_eq(known, &index)
                        && *known_center == center
                        && *local == graph.local
                        && *known_filter == filter
                });
        if unchanged {
            return;
        }
        // Typing in the filter waits for a pause: each keystroke used to
        // start a full layout that could not be stopped. A newer change
        // drops this task while it still waits.
        let only_filter_changed =
            graph
                .source
                .as_ref()
                .is_some_and(|(known, known_center, local, known_filter)| {
                    Arc::ptr_eq(known, &index)
                        && *known_center == center
                        && *local == graph.local
                        && *known_filter != filter
                });
        graph.source = Some((index.clone(), center.clone(), graph.local, filter.clone()));
        let local = graph.local;
        let previous = graph.view.clone();
        graph._task = Some(cx.spawn(async move |this, cx| {
            if only_filter_changed {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(200))
                    .await;
            }
            let view = cx
                .background_executor()
                .spawn(async move {
                    graph_view(&index, center.as_ref(), local, &filter, previous.as_ref())
                })
                .await;
            let _ = this.update(cx, |editor, cx| {
                if let Some(graph) = editor.graph.as_mut()
                    && !graph
                        .view
                        .as_ref()
                        .is_some_and(|known| Arc::ptr_eq(known, &view))
                {
                    graph.view = Some(view);
                    graph.hovered = None;
                    graph.camera = Camera::default();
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
        let current = graph
            .center
            .as_ref()
            .map(|(_, canonical)| canonical.clone());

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
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.dialog_title)
                    .child(strings.graph_title.clone()),
            )
            .child(
                // The input draws its own frame.
                div()
                    .ml(px(12.0))
                    .w(px(260.0))
                    .child(graph.filter_input.clone()),
            )
            .child(div().flex_1())
            .child({
                let on = graph.show_orphans;
                div()
                    .id("graph-orphans")
                    .px(px(10.0))
                    .py(px(2.0))
                    .rounded(px(d.menu_item_radius))
                    .cursor_pointer()
                    .text_color(if on {
                        c.text_default
                    } else {
                        c.text_placeholder
                    })
                    .when(on, |button| button.bg(c.dialog_secondary_button_bg))
                    .hover(|button| button.bg(c.dialog_secondary_button_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(graph) = this.graph.as_mut() {
                            graph.show_orphans = !graph.show_orphans;
                            cx.notify();
                        }
                    }))
                    .child(strings.graph_orphans.clone())
            })
            .child(
                div()
                    .id("graph-coloring")
                    .px(px(10.0))
                    .py(px(2.0))
                    .rounded(px(d.menu_item_radius))
                    .cursor_pointer()
                    .text_color(if graph.coloring == GraphColoring::None {
                        c.text_placeholder
                    } else {
                        c.text_default
                    })
                    .when(graph.coloring != GraphColoring::None, |button| {
                        button.bg(c.dialog_secondary_button_bg)
                    })
                    .hover(|button| button.bg(c.dialog_secondary_button_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(graph) = this.graph.as_mut() {
                            graph.coloring = graph.coloring.next();
                            cx.notify();
                        }
                    }))
                    .child(match graph.coloring {
                        GraphColoring::None => strings.graph_colors_none.clone(),
                        GraphColoring::Folder => strings.graph_colors_folder.clone(),
                        GraphColoring::Tag => strings.graph_colors_tag.clone(),
                    }),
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
            // Neither a folder nor a saved note: there are no notes to read.
            None if self.workspace.folder.is_none() && self.file_path.is_none() => div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(c.text_placeholder)
                .child(strings.graph_empty.clone())
                .into_any_element(),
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
            Some(view) => self.render_graph_canvas(
                view.clone(),
                graph.hovered,
                graph.coloring,
                current,
                theme,
                cx,
            ),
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
        coloring: GraphColoring,
        current: Option<PathBuf>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = &theme.colors;
        let t = &theme.typography;
        let derived = self
            .graph
            .as_ref()
            .map(|graph| {
                let mut cached = graph.derived.borrow_mut();
                match cached.as_ref() {
                    Some(known)
                        if Arc::ptr_eq(&known.view, &view)
                            && known.coloring == coloring
                            && known.current == current =>
                    {
                        known.clone()
                    }
                    _ => {
                        let fresh =
                            Rc::new(GraphDerived::new(view.clone(), coloring, current.clone()));
                        *cached = Some(fresh.clone());
                        fresh
                    }
                }
            })
            .unwrap_or_else(|| Rc::new(GraphDerived::new(view.clone(), coloring, current)));
        let groups = &derived.groups;
        let paint_derived = derived.clone();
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
        let current_node = derived.current_node;
        let (canvas_bounds, camera) = self
            .graph
            .as_ref()
            .map(|graph| (graph.canvas_bounds.clone(), graph.camera))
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
                        let (from, to) = (
                            camera.apply(view.positions[left]),
                            camera.apply(view.positions[right]),
                        );
                        // Both ends beyond the same edge of the view: the
                        // line cannot cross it.
                        if edge_outside_view(from, to) {
                            continue;
                        }
                        builder.move_to(graph_point(bounds, from));
                        builder.line_to(graph_point(bounds, to));
                        any = true;
                    }
                    if any && let Ok(path) = builder.build() {
                        window.paint_path(path, color);
                    }
                }
                let scale = dot_scale(view.nodes.len(), camera.zoom);
                for (index, node) in view.nodes.iter().enumerate() {
                    let at = camera.apply(view.positions[index]);
                    if !camera_shows(at) {
                        continue;
                    }
                    let size = dot_size(node.degree, scale);
                    let centre = graph_point(bounds, at);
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
                        paint_derived.node_colors[index].unwrap_or(dot_color)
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

        let labelled = &derived.labelled;
        // Zoomed in far enough that few notes are in view, every one of
        // them gets its label.
        let visible = (0..view.nodes.len())
            .filter(|&index| camera_shows(camera.apply(view.positions[index])))
            .collect::<Vec<_>>();
        let all_labels = visible.len() <= ALL_LABELS_UP_TO;
        let scale = dot_scale(view.nodes.len(), camera.zoom);
        let labels = visible
            .iter()
            .map(|&index| (index, &view.nodes[index]))
            .filter(|(index, _)| {
                all_labels
                    || current_node == Some(*index)
                    || hovered == Some(*index)
                    || linked.contains(index)
                    || labelled.contains(index)
            })
            .map(|(index, node)| {
                let size = dot_size(node.degree, scale);
                let (x, y) = camera.apply(view.positions[index]);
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
        let wheel_bounds = canvas_bounds.clone();
        let pinch_bounds = canvas_bounds.clone();
        let panning = self
            .graph
            .as_ref()
            .is_some_and(|graph| graph.pan.is_some_and(|(_, _, moved)| moved));
        div()
            .id("graph-canvas")
            .flex_1()
            .relative()
            .overflow_hidden()
            .when(hovered.is_some(), |canvas| canvas.cursor_pointer())
            .when(panning, |canvas| canvas.cursor_grabbing())
            .on_scroll_wheel(cx.listener(move |this, event: &ScrollWheelEvent, _, cx| {
                let delta = event.delta.pixel_delta(px(20.0));
                // Up (or two fingers away) zooms in, as in Obsidian.
                let factor = (f32::from(delta.y) * 0.004).exp();
                this.zoom_graph(wheel_bounds.get(), event.position, factor, cx);
            }))
            .on_pinch(cx.listener(move |this, event: &PinchEvent, _, cx| {
                this.zoom_graph(pinch_bounds.get(), event.position, event.delta.exp(), cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, _| {
                    if let Some(graph) = this.graph.as_mut()
                        && graph.hovered.is_none()
                    {
                        graph.pan = Some((event.position, graph.camera.offset, false));
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| this.end_graph_pan(cx)),
            )
            // Released outside the canvas: the pan ends all the same.
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| this.end_graph_pan(cx)),
            )
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                let Some(graph) = this.graph.as_mut() else {
                    return;
                };
                // A release the canvas never saw (another window, or the
                // pointer left the app): no button is down any more.
                if graph.pan.is_some() && !event.dragging() {
                    this.end_graph_pan(cx);
                }
                let Some(graph) = this.graph.as_mut() else {
                    return;
                };
                if let Some((start, offset, moved)) = graph.pan.as_mut()
                    && event.dragging()
                    && let Some(bounds) = hover_bounds.get()
                {
                    let (width, height) = graph_area(bounds);
                    let dx = f32::from(event.position.x - start.x);
                    let dy = f32::from(event.position.y - start.y);
                    *moved |= dx.abs() + dy.abs() > 3.0;
                    if *moved {
                        graph.camera.offset = (offset.0 + dx / width, offset.1 + dy / height);
                        cx.notify();
                    }
                    return;
                }
                let next = hover_bounds
                    .get()
                    .and_then(|bounds| node_at(&hover_view, bounds, graph.camera, event.position));
                if graph.hovered != next {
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
            .when(!groups.is_empty(), |canvas| {
                // Legend of the colour groups, bottom left. It takes the
                // mouse, so a click or drag on it neither pans the graph
                // nor hits a node behind it.
                canvas.child(
                    div()
                        .occlude()
                        .absolute()
                        .left(px(8.0))
                        .bottom(px(8.0))
                        .p(px(8.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .rounded(px(6.0))
                        .bg(c.dialog_surface)
                        .border(px(1.0))
                        .border_color(c.dialog_border)
                        .text_size(px(t.dialog_body_size * 0.85))
                        .children(groups.iter().map(|(name, count, color)| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(div().size(px(9.0)).rounded_full().bg(*color))
                                .child(
                                    div()
                                        .text_color(c.text_default)
                                        .child(SharedString::from(name.clone())),
                                )
                                .child(
                                    div()
                                        .text_color(c.text_placeholder)
                                        .child(SharedString::from(count.to_string())),
                                )
                        })),
                )
            })
            .into_any_element()
    }
}

impl Editor {
    /// Ends a pan of the graph, redrawing if it moved the camera.
    fn end_graph_pan(&mut self, cx: &mut Context<Self>) {
        if let Some(graph) = self.graph.as_mut()
            && graph.pan.take().is_some_and(|(_, _, moved)| moved)
        {
            cx.notify();
        }
    }

    /// Zooms the graph by `factor`, keeping the point under `position` in
    /// place.
    fn zoom_graph(
        &mut self,
        bounds: Option<Bounds<Pixels>>,
        position: Point<Pixels>,
        factor: f32,
        cx: &mut Context<Self>,
    ) {
        let (Some(graph), Some(bounds)) = (self.graph.as_mut(), bounds) else {
            return;
        };
        let camera = graph.camera.zoomed_at(graph_unit(bounds, position), factor);
        if camera != graph.camera {
            graph.camera = camera;
            graph.hovered = None;
            cx.notify();
        }
    }
}

/// Zoom and pan of the graph: maps layout positions (0..1) to view
/// positions (0..1 is the visible area).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Camera {
    zoom: f32,
    offset: (f32, f32),
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            offset: (0.0, 0.0),
        }
    }
}

impl Camera {
    const MIN_ZOOM: f32 = 0.5;
    const MAX_ZOOM: f32 = 40.0;

    fn apply(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (
            (x - 0.5) * self.zoom + 0.5 + self.offset.0,
            (y - 0.5) * self.zoom + 0.5 + self.offset.1,
        )
    }

    /// Zoomed by `factor` with the view point `anchor` staying in place.
    fn zoomed_at(self, anchor: (f32, f32), factor: f32) -> Self {
        let zoom = (self.zoom * factor).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        // The layout point under the anchor, before and after.
        let under = |value: f32, offset: f32| (value - 0.5 - offset) / self.zoom + 0.5;
        let (x, y) = (
            under(anchor.0, self.offset.0),
            under(anchor.1, self.offset.1),
        );
        Self {
            zoom,
            offset: (
                anchor.0 - 0.5 - (x - 0.5) * zoom,
                anchor.1 - 0.5 - (y - 0.5) * zoom,
            ),
        }
    }
}

/// Whether a view position is (about) in the visible area.
/// Whether a line between two view points lies entirely beyond one side of
/// the view (with the same margin as [`camera_shows`]).
fn edge_outside_view(from: (f32, f32), to: (f32, f32)) -> bool {
    const MARGIN: f32 = 0.1;
    (from.0 < -MARGIN && to.0 < -MARGIN)
        || (from.0 > 1.0 + MARGIN && to.0 > 1.0 + MARGIN)
        || (from.1 < -MARGIN && to.1 < -MARGIN)
        || (from.1 > 1.0 + MARGIN && to.1 > 1.0 + MARGIN)
}

fn camera_shows((x, y): (f32, f32)) -> bool {
    const MARGIN: f32 = 0.1;
    (-MARGIN..=1.0 + MARGIN).contains(&x) && (-MARGIN..=1.0 + MARGIN).contains(&y)
}

/// Space around the nodes inside the graph panel.
const GRAPH_PADDING: f32 = 36.0;

/// Width and height of the area the view positions 0..1 span.
fn graph_area(bounds: Bounds<Pixels>) -> (f32, f32) {
    (
        f32::from(bounds.size.width - px(GRAPH_PADDING * 2.0)).max(1.0),
        f32::from(bounds.size.height - px(GRAPH_PADDING * 2.0)).max(1.0),
    )
}

/// Where the view position (0..1 on both axes) lies within `bounds`.
fn graph_point(bounds: Bounds<Pixels>, (x, y): (f32, f32)) -> Point<Pixels> {
    let (width, height) = graph_area(bounds);
    point(
        bounds.origin.x + px(GRAPH_PADDING + width * x),
        bounds.origin.y + px(GRAPH_PADDING + height * y),
    )
}

/// The view position of the window point `position`.
fn graph_unit(bounds: Bounds<Pixels>, position: Point<Pixels>) -> (f32, f32) {
    let (width, height) = graph_area(bounds);
    (
        (f32::from(position.x - bounds.origin.x) - GRAPH_PADDING) / width,
        (f32::from(position.y - bounds.origin.y) - GRAPH_PADDING) / height,
    )
}

/// Smaller dots when there are many, so the graph does not turn into one
/// grey area; zooming in makes them grow again (more slowly than the
/// distances).
fn dot_scale(count: usize, zoom: f32) -> f32 {
    (400.0 / count.max(1) as f32).sqrt().clamp(0.45, 1.0) * zoom.sqrt().clamp(0.7, 3.0)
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
fn node_at(
    view: &GraphView,
    bounds: Bounds<Pixels>,
    camera: Camera,
    position: Point<Pixels>,
) -> Option<usize> {
    let scale = dot_scale(view.nodes.len(), camera.zoom);
    view.nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            let centre = graph_point(bounds, camera.apply(view.positions[index]));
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

    use super::{
        Camera, GraphColoring, GraphFilter, GraphNode, GraphView, QuadTree, graph_groups,
        graph_view, layout, node_at,
    };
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
        let view = graph_view(&index(), None, false, &GraphFilter::default(), None);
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
        let view = graph_view(
            &index(),
            Some(&PathBuf::from("/v/C.md")),
            true,
            &GraphFilter::default(),
            None,
        );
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
            folder: String::new(),
            tag: None,
        };
        let view = GraphView {
            nodes: vec![node("A"), node("B")],
            edges: Vec::new(),
            positions: vec![(0.0, 0.0), (1.0, 1.0)],
        };
        // 36 px padding on each side of a 272 px square: 0..1 maps to 36..236.
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(272.0), px(272.0)));
        assert_eq!(
            node_at(&view, bounds, Camera::default(), point(px(37.0), px(35.0))),
            Some(0)
        );
        assert_eq!(
            node_at(
                &view,
                bounds,
                Camera::default(),
                point(px(236.0), px(238.0))
            ),
            Some(1)
        );
        assert_eq!(
            node_at(
                &view,
                bounds,
                Camera::default(),
                point(px(136.0), px(136.0))
            ),
            None
        );
    }

    #[test]
    fn zooming_keeps_the_point_under_the_mouse_in_place() {
        let camera = Camera::default();
        let anchor = (0.8, 0.3);
        let zoomed = camera.zoomed_at(anchor, 4.0);
        // The layout point that was under the anchor still is.
        let before = (0.8, 0.3);
        let after = zoomed.apply(before);
        assert!((after.0 - anchor.0).abs() < 1e-5 && (after.1 - anchor.1).abs() < 1e-5);
        // Other points move away from the anchor.
        let far = zoomed.apply((0.5, 0.5));
        assert!((far.0 - anchor.0).abs() > (0.5_f32 - anchor.0).abs());
        // Zoom stays within its limits.
        assert_eq!(camera.zoomed_at(anchor, 1000.0).zoom, Camera::MAX_ZOOM);
        assert_eq!(camera.zoomed_at(anchor, 0.0001).zoom, Camera::MIN_ZOOM);
    }

    #[test]
    fn a_zoomed_view_finds_the_node_under_the_mouse() {
        let node = |name: &str| GraphNode {
            path: format!("/v/{name}.md").into(),
            name: name.into(),
            degree: 0,
            folder: String::new(),
            tag: None,
        };
        let view = GraphView {
            nodes: vec![node("A"), node("B")],
            edges: Vec::new(),
            positions: vec![(0.5, 0.5), (0.55, 0.5)],
        };
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(272.0), px(272.0)));
        // Unzoomed, the two dots are 10 px apart; zoomed 10x they are 100 px.
        let camera = Camera::default().zoomed_at((0.5, 0.5), 10.0);
        assert_eq!(
            node_at(&view, bounds, camera, point(px(136.0), px(136.0))),
            Some(0)
        );
        assert_eq!(
            node_at(&view, bounds, camera, point(px(236.0), px(136.0))),
            Some(1)
        );
        assert_eq!(
            node_at(&view, bounds, camera, point(px(186.0), px(136.0))),
            None
        );
    }

    #[test]
    fn reading_the_same_notes_again_keeps_the_layout() {
        let first = graph_view(&index(), None, false, &GraphFilter::default(), None);
        let again = graph_view(&index(), None, false, &GraphFilter::default(), Some(&first));
        assert!(std::sync::Arc::ptr_eq(&first, &again));
        // Another selection of notes is laid out anew.
        let local = graph_view(
            &index(),
            Some(&PathBuf::from("/v/C.md")),
            true,
            &GraphFilter::default(),
            Some(&first),
        );
        assert!(!std::sync::Arc::ptr_eq(&first, &local));
    }

    fn vault() -> LinkIndex {
        let sources: Vec<(PathBuf, String)> = vec![
            (
                "/v/Kaffee/Bohnen.md".into(),
                "#roestung [[Espresso]]".into(),
            ),
            ("/v/Kaffee/Espresso.md".into(), "#roestung/dunkel".into()),
            ("/v/Team/Theke.md".into(), "#team [[Espresso]]".into()),
            ("/v/Lose.md".into(), String::new()),
        ];
        let files = sources.iter().map(|(path, _)| path.clone()).collect();
        LinkIndex::from_sources(Path::new("/v"), files, sources)
    }

    fn filtered(query: &str, show_orphans: bool) -> Vec<String> {
        let filter = GraphFilter {
            query: query.into(),
            show_orphans,
        };
        let view = graph_view(&vault(), None, false, &filter, None);
        names(&view).into_iter().map(str::to_string).collect()
    }

    #[test]
    fn the_filter_matches_names_paths_and_tags() {
        assert_eq!(filtered("", true), ["Bohnen", "Espresso", "Lose", "Theke"]);
        assert_eq!(filtered("espr", true), ["Espresso"]);
        assert_eq!(filtered("path:kaffee", true), ["Bohnen", "Espresso"]);
        // A tag matches itself and the tags nested below it.
        assert_eq!(filtered("tag:#roestung", true), ["Bohnen", "Espresso"]);
        assert_eq!(filtered("tag:roestung/dunkel", true), ["Espresso"]);
        // A tag still being typed filters nothing yet.
        assert_eq!(filtered("tag:#", true), filtered("", true));
        assert_eq!(filtered("tag:", true), filtered("", true));
        // All words must match.
        assert_eq!(filtered("path:kaffee bohnen", true), ["Bohnen"]);
        // Notes without links can be hidden.
        assert_eq!(filtered("", false), ["Bohnen", "Espresso", "Theke"]);
    }

    #[test]
    fn edges_beyond_one_side_of_the_view_are_skipped() {
        use super::edge_outside_view;
        assert!(edge_outside_view((-0.5, 0.2), (-0.3, 0.9)));
        assert!(edge_outside_view((0.2, 1.4), (0.8, 1.2)));
        // Crossing the view, or with one end inside, it is drawn.
        assert!(!edge_outside_view((-0.5, 0.5), (1.5, 0.5)));
        assert!(!edge_outside_view((0.5, 0.5), (3.0, 3.0)));
        assert!(!edge_outside_view((-0.5, 1.5), (1.5, -0.5)));
    }

    #[test]
    fn groups_by_folder_and_tag_are_coloured_largest_first() {
        let view = graph_view(&vault(), None, false, &GraphFilter::default(), None);
        let folders = graph_groups(&view, GraphColoring::Folder);
        let summary = folders
            .iter()
            .map(|(name, count, _)| (name.as_str(), *count))
            .collect::<Vec<_>>();
        // Notes at the vault root have no folder group.
        assert_eq!(summary, [("Kaffee", 2), ("Team", 1)]);
        assert_ne!(folders[0].2, folders[1].2);
        let tags = graph_groups(&view, GraphColoring::Tag);
        assert_eq!(tags.len(), 3);
        assert!(graph_groups(&view, GraphColoring::None).is_empty());
    }
}
