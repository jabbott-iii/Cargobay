// Copyright 2026 Joseph Anthony Abbott III
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! A layered graph layout, for flowcharts, class diagrams and state
//! diagrams: boxes in ranks, edges from rank to rank.
//!
//! It follows the method of Sugiyama, Tagawa, and Toda (1981), as Graphviz's
//! `dot` and Mermaid's dagre do, in five steps:
//!
//! 1. **Cycles.** A depth-first search turns each edge that closes a cycle
//!    around, so the graph has a direction to rank along.
//! 2. **Ranks.** Each box goes one rank past the boxes with edges into it,
//!    and a box with no edges in moves down next to its first successor.
//!    When any edge has a label, every edge spans at least two ranks, so
//!    its label can sit in the rank between its ends.
//! 3. **Dummies.** An edge that spans ranks gets a small invisible box in
//!    each rank it crosses, and its label is the dummy in the middle, sized
//!    to the label, so no label lands on a box.
//! 4. **Order.** Each rank is sorted by the mean position of its neighbors
//!    in the rank before, then after, many times over, keeping the order
//!    with the fewest crossings.
//! 5. **Coordinates.** Each box is pulled toward its neighbors, while
//!    keeping its rank's order and spacing, by isotonic regression, a
//!    least-squares fit that keeps the order.
//!
//! A cluster, a flowchart's subgraph, is drawn as a frame around its
//! members. Its members stay next to one another in each rank, other boxes
//! are pushed out of its frame, and when its members share no edge they
//! share one rank. An edge may end at a cluster's frame instead of a box.
//! A cluster may sit inside another, whose frame then holds its frame,
//! with room for its own title above it.
//!
//! A box may sit beside another, as a note does: in the same rank, next to
//! it on the side it asks for, and kept out of the ordering. An edge from a
//! box to itself with a label gets such a place too, for its label, so the
//! label never lands on a box.
//!
//! Coordinates are worked out along two axes: `v` runs along the ranks
//! (down, or right) and `u` across them, then mapped to `x` and `y`.

/// The way the ranks run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Direction {
    /// Top to bottom: Mermaid's `TB`.
    Down,
    /// Left to right: Mermaid's `LR`.
    Right,
}

/// A point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Point {
    pub(super) x: f64,
    pub(super) y: f64,
}

/// A rectangle, by its top left corner and its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rect {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) w: f64,
    pub(super) h: f64,
}

impl Rect {
    /// Its right edge.
    pub(super) fn right(&self) -> f64 {
        self.x + self.w
    }

    /// Its bottom edge.
    pub(super) fn bottom(&self) -> f64 {
        self.y + self.h
    }

    /// Its center.
    pub(super) fn center(&self) -> Point {
        Point {
            x: self.x + self.w / 2.0,
            y: self.y + self.h / 2.0,
        }
    }

    /// Whether it and `other` share any area.
    #[cfg(test)]
    pub(super) fn overlaps(&self, other: &Rect) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    /// Whether `other` lies wholly inside it.
    #[cfg(test)]
    pub(super) fn contains(&self, other: &Rect) -> bool {
        other.x >= self.x
            && other.y >= self.y
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }
}

/// A box to lay out: its size, the cluster it belongs to, if any, and the
/// box it sits beside, if any.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Node {
    pub(super) width: f64,
    pub(super) height: f64,
    pub(super) cluster: Option<usize>,
    /// The box it sits next to in that box's rank, and on which side, as a
    /// note does. Such a box has no edges and belongs to the same cluster
    /// as the box it sits beside, which sits beside no other.
    pub(super) beside: Option<(usize, Side)>,
}

/// The side of a box that a box beside it takes, along their rank: before
/// is left when the ranks run down and above when they run right; after is
/// right or below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Before,
    After,
}

/// An end of an edge: a box, or a cluster's frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    Node(usize),
    Cluster(usize),
}

/// An edge to lay out: its ends, and the size of its label, if it has one.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Edge {
    pub(super) from: End,
    pub(super) to: End,
    pub(super) label: Option<(f64, f64)>,
}

/// A cluster: the size of its title, which its frame holds at its top left,
/// and the cluster it sits inside, if any.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Cluster {
    pub(super) title: (f64, f64),
    pub(super) parent: Option<usize>,
}

/// What to lay out.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Graph {
    pub(super) direction: Direction,
    pub(super) nodes: Vec<Node>,
    pub(super) edges: Vec<Edge>,
    pub(super) clusters: Vec<Cluster>,
}

/// Where an edge runs: the points of its path, from its first end to its
/// second, and the center of its label, if it has one.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Route {
    pub(super) points: Vec<Point>,
    pub(super) label: Option<Point>,
}

/// The finished layout, in the same order as the graph's nodes, edges and
/// clusters. A cluster with no members gets an empty frame at the origin.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Layout {
    pub(super) nodes: Vec<Rect>,
    pub(super) edges: Vec<Route>,
    pub(super) clusters: Vec<Rect>,
    /// Each node's rank, counted from 0.
    pub(super) ranks: Vec<usize>,
    pub(super) width: f64,
    pub(super) height: f64,
}

/// The space between two boxes in a rank.
const NODE_GAP: f64 = 30.0;
/// The space between a box and a dummy, or two dummies, in a rank.
const DUMMY_GAP: f64 = 12.0;
/// The space between two ranks of boxes.
const RANK_GAP: f64 = 48.0;
/// The space between a cluster's frame and its members.
const FRAME_PAD: f64 = 14.0;
/// The space a frame keeps from the boxes outside it.
const FRAME_GAP: f64 = 16.0;
/// The space around the whole drawing.
const MARGIN: f64 = 12.0;
/// The space between the ends of edges that leave or meet one side of a
/// box.
const PORT_GAP: f64 = 14.0;
/// How many sweeps the ordering makes.
const SWEEPS: usize = 28;
/// How many rounds the coordinates are pulled toward their neighbors.
const ROUNDS: usize = 16;
/// How far an edge from a box to itself loops out from the box's side.
const LOOP_REACH: f64 = 22.0;
/// The room the loop takes before its label, in the label's place.
const LOOP_ROOM: f64 = 20.0;

/// What sits in a rank: a box, or a dummy of an edge.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Real(usize),
    Dummy,
}

/// A box or dummy in a rank, with its extent across the ranks (`u`) and
/// along them (`v`).
#[derive(Clone, Debug, PartialEq)]
struct Item {
    kind: Kind,
    rank: usize,
    eu: f64,
    ev: f64,
    /// For a box, its cluster; for the label of an edge from a box to
    /// itself, that box's.
    cluster: Option<usize>,
    /// The item it sits beside, and on which side: a box's
    /// [`Node::beside`], or for that label, its box.
    beside: Option<(usize, Side)>,
}

/// The space between two parts of a graph that share no edge.
const PART_GAP: f64 = 24.0;

/// Lays out `graph`. When it falls into parts that share no edge, and has
/// no clusters, each part of two boxes or more is laid out alone, and the
/// parts are set side by side across the ranks, in the order of their first
/// boxes, so one part does not stretch another. Boxes with no edge at all
/// join the largest part, which places them in its emptiest ranks.
pub(super) fn layout(graph: &Graph) -> Layout {
    let parts = parts(graph);
    if parts.len() < 2 || !graph.clusters.is_empty() {
        return layout_one(graph);
    }
    let mut nodes = vec![
        Rect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0
        };
        graph.nodes.len()
    ];
    let mut edges = vec![
        Route {
            points: Vec::new(),
            label: None,
        };
        graph.edges.len()
    ];
    let mut ranks = vec![0; graph.nodes.len()];
    let mut offset = 0.0;
    let mut across: f64 = 0.0;
    for part in &parts {
        let local = |i: usize| part.iter().position(|&m| m == i);
        let owned: Vec<usize> = (0..graph.edges.len())
            .filter(|&e| match graph.edges[e].from {
                End::Node(i) => local(i).is_some(),
                End::Cluster(_) => false,
            })
            .collect();
        let sub = Graph {
            direction: graph.direction,
            nodes: part
                .iter()
                .map(|&i| Node {
                    beside: graph.nodes[i]
                        .beside
                        .and_then(|(t, side)| local(t).map(|at| (at, side))),
                    ..graph.nodes[i].clone()
                })
                .collect(),
            edges: owned
                .iter()
                .map(|&e| {
                    let edge = &graph.edges[e];
                    let map = |end: End| match end {
                        End::Node(i) => End::Node(local(i).unwrap_or(0)),
                        End::Cluster(c) => End::Cluster(c),
                    };
                    Edge {
                        from: map(edge.from),
                        to: map(edge.to),
                        label: edge.label,
                    }
                })
                .collect(),
            clusters: Vec::new(),
        };
        let done = layout_one(&sub);
        let shift = |p: Point| match graph.direction {
            Direction::Down => Point {
                x: p.x + offset,
                y: p.y,
            },
            Direction::Right => Point {
                x: p.x,
                y: p.y + offset,
            },
        };
        for (at, &i) in part.iter().enumerate() {
            let r = done.nodes[at];
            let corner = shift(Point { x: r.x, y: r.y });
            nodes[i] = Rect {
                x: corner.x,
                y: corner.y,
                ..r
            };
            ranks[i] = done.ranks[at];
        }
        for (route, &e) in done.edges.iter().zip(&owned) {
            edges[e] = Route {
                points: route.points.iter().map(|&p| shift(p)).collect(),
                label: route.label.map(shift),
            };
        }
        let (size_across, size_along) = match graph.direction {
            Direction::Down => (done.width, done.height),
            Direction::Right => (done.height, done.width),
        };
        offset += size_across - MARGIN + PART_GAP - MARGIN;
        across = across.max(size_along);
    }
    let total = offset - PART_GAP + 2.0 * MARGIN;
    let (width, height) = match graph.direction {
        Direction::Down => (total, across),
        Direction::Right => (across, total),
    };
    Layout {
        nodes,
        edges,
        clusters: Vec::new(),
        ranks,
        width,
        height,
    }
}

/// The parts of `graph` that share no edge, each a list of its boxes in
/// order, in the order of their first boxes; a box beside another goes with
/// it, and boxes with no edge at all go into the largest part.
fn parts(graph: &Graph) -> Vec<Vec<usize>> {
    let n = graph.nodes.len();
    // Union-find over the edges between boxes.
    let mut parent: Vec<usize> = (0..n).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut linked = vec![false; n];
    let beside = graph
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(i, node)| node.beside.map(|(t, _)| (i, t)));
    let pairs = graph
        .edges
        .iter()
        .filter_map(|edge| match (edge.from, edge.to) {
            (End::Node(a), End::Node(b)) => Some((a, b)),
            _ => None,
        })
        .chain(beside);
    for (a, b) in pairs {
        if a != b && a < n && b < n {
            linked[a] = true;
            linked[b] = true;
            let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
            parent[ra.max(rb)] = ra.min(rb);
        }
    }
    let mut parts: Vec<Vec<usize>> = Vec::new();
    let mut part_of_root: Vec<Option<usize>> = vec![None; n];
    let mut loose = Vec::new();
    for (i, &is_linked) in linked.iter().enumerate() {
        if !is_linked {
            loose.push(i);
            continue;
        }
        let r = root(&mut parent, i);
        match part_of_root[r] {
            Some(p) => parts[p].push(i),
            None => {
                part_of_root[r] = Some(parts.len());
                parts.push(vec![i]);
            }
        }
    }
    if parts.is_empty() {
        return vec![loose];
    }
    let largest = (0..parts.len())
        .max_by(|&a, &b| parts[a].len().cmp(&parts[b].len()).then(b.cmp(&a)))
        .unwrap_or(0);
    parts[largest].extend(loose);
    parts[largest].sort_unstable();
    parts
}

/// Lays out `graph` as one part.
fn layout_one(graph: &Graph) -> Layout {
    let n = graph.nodes.len();
    let members = cluster_members(graph);
    let minlen = if graph.edges.iter().any(|edge| edge.label.is_some()) {
        2
    } else {
        1
    };
    let groups = rank_pairs(graph, &members);
    let pairs = groups.concat();
    let ranks = assign_ranks(n, &groups, minlen, &members);
    let mut ranks = spread_loose(graph, ranks, &pairs, minlen);
    for (index, node) in graph.nodes.iter().enumerate() {
        if let Some((target, _)) = node.beside
            && target < n
        {
            ranks[index] = ranks[target];
        }
    }
    let ancestry = ancestry(graph);

    // The items: the boxes first, by their index, then the dummies.
    let (eu_of, ev_of) = axes(graph.direction);
    let mut items: Vec<Item> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| Item {
            kind: Kind::Real(index),
            rank: ranks[index],
            eu: eu_of(node.width, node.height),
            ev: ev_of(node.width, node.height),
            cluster: node.cluster,
            beside: node.beside.filter(|&(target, _)| target < n),
        })
        .collect();
    let chains: Vec<Chain> = graph
        .edges
        .iter()
        .map(|edge| make_chain(edge, &ranks, &members, &mut items, graph.direction))
        .collect();

    let rank_count = items
        .iter()
        .map(|item| item.rank)
        .max()
        .map_or(0, |r| r + 1);
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); rank_count];
    let (up, down) = neighbors(&items, &chains);
    initial_order(&items, &up, &mut layers);
    order(&items, &up, &down, &ancestry, &mut layers);
    place_beside(&items, &mut layers);

    // A frame also holds the labels of its members' edges to themselves.
    let mut framed = members;
    for (index, item) in items.iter().enumerate().skip(n) {
        if item.beside.is_some() {
            for &cluster in chain_of(&ancestry, item.cluster) {
                framed[cluster].push(index);
            }
        }
    }
    let ctx = Ctx {
        graph,
        pads: pads(graph, &items, &framed),
        ancestry,
    };
    let v = v_coordinates(&ctx, &items, &layers, &framed);
    let owners = owners(&ctx, &items, &layers);
    let mut u = u_coordinates(&ctx, &items, &layers, &owners, &up, &down);
    push_out_of_frames(&ctx, &items, &layers, &owners, &framed, &mut u);

    finish(&ctx, &items, &chains, &framed, &u, &v)
}

/// What the coordinate steps share: the graph, how much room each
/// cluster's frame takes around its members ([`pads`]), and each cluster
/// with the clusters around it ([`ancestry`]).
struct Ctx<'a> {
    graph: &'a Graph,
    pads: Vec<[f64; 4]>,
    ancestry: Vec<Vec<usize>>,
}

/// Each cluster followed by the clusters it sits inside, innermost first.
/// A parent that is out of range, or that would close a loop, ends the
/// list.
fn ancestry(graph: &Graph) -> Vec<Vec<usize>> {
    (0..graph.clusters.len())
        .map(|cluster| {
            let mut list = vec![cluster];
            let mut at = graph.clusters[cluster].parent;
            while let Some(c) = at {
                if c >= graph.clusters.len() || list.contains(&c) {
                    break;
                }
                list.push(c);
                at = graph.clusters[c].parent;
            }
            list
        })
        .collect()
}

/// The clusters around an item of the cluster `cluster`, innermost first:
/// none when it is in none.
fn chain_of(ancestry: &[Vec<usize>], cluster: Option<usize>) -> &[usize] {
    cluster
        .and_then(|c| ancestry.get(c))
        .map_or(&[], Vec::as_slice)
}

/// How much the frames between an item of the cluster `own` and the
/// cluster `outer` add on the side `side` of [`pads`]: the pads of every
/// frame around the item inside `outer`'s.
fn inner_pads(ctx: &Ctx, own: Option<usize>, outer: usize, side: usize) -> f64 {
    chain_of(&ctx.ancestry, own)
        .iter()
        .take_while(|&&c| c != outer)
        .map(|&c| ctx.pads.get(c).map_or(0.0, |pads| pads[side]))
        .sum()
}

/// How far a frame's title sits in from its left side, and keeps from its
/// right.
pub(super) const TITLE_INSET: f64 = 12.0;

/// How much more each cluster's frame takes than its members, at the start
/// and the end of each axis: [start of `u`, end of `u`, start of `v`, end of
/// `v`]. The title sits at the frame's top, and a frame is at least as wide
/// as its title.
fn pads(graph: &Graph, items: &[Item], members: &[Vec<usize>]) -> Vec<[f64; 4]> {
    graph
        .clusters
        .iter()
        .enumerate()
        .map(|(c, cluster)| {
            let (title_w, title_h) = cluster.title;
            let list = members.get(c).map(Vec::as_slice).unwrap_or(&[]);
            let need = title_w + 2.0 * TITLE_INSET;
            match graph.direction {
                Direction::Down => {
                    // The widest rank of members, with the gaps between them.
                    let mut widths: std::collections::BTreeMap<usize, (f64, usize)> =
                        std::collections::BTreeMap::new();
                    for &m in list {
                        let entry = widths.entry(items[m].rank).or_insert((0.0, 0));
                        entry.0 += items[m].eu;
                        entry.1 += 1;
                    }
                    let widest = widths
                        .values()
                        .map(|&(w, k)| w + NODE_GAP * k.saturating_sub(1) as f64)
                        .fold(0.0, f64::max);
                    let extra = ((need - widest - 2.0 * FRAME_PAD) / 2.0).max(0.0);
                    [
                        FRAME_PAD + extra,
                        FRAME_PAD + extra,
                        FRAME_PAD + title_h,
                        FRAME_PAD,
                    ]
                }
                Direction::Right => {
                    let first = list.iter().map(|&m| items[m].rank).min();
                    let last = list.iter().map(|&m| items[m].rank).max();
                    let extra = if first == last {
                        let deepest = list.iter().map(|&m| items[m].ev).fold(0.0, f64::max);
                        ((need - deepest - 2.0 * FRAME_PAD) / 2.0).max(0.0)
                    } else {
                        0.0
                    };
                    [
                        FRAME_PAD + title_h,
                        FRAME_PAD,
                        FRAME_PAD + extra,
                        FRAME_PAD + extra,
                    ]
                }
            }
        })
        .collect()
}

/// `ranks` with each box that has no edge and no cluster moved to the rank
/// whose boxes take the least room across, so that such boxes fill out the
/// drawing instead of piling up in the first rank.
fn spread_loose(
    graph: &Graph,
    mut ranks: Vec<usize>,
    pairs: &[(usize, usize)],
    minlen: usize,
) -> Vec<usize> {
    let n = graph.nodes.len();
    let linked: Vec<bool> = (0..n)
        .map(|i| pairs.iter().any(|&(a, b)| a == i || b == i))
        .collect();
    let loose: Vec<usize> = (0..n)
        .filter(|&i| {
            !linked[i] && graph.nodes[i].cluster.is_none() && graph.nodes[i].beside.is_none()
        })
        .collect();
    if loose.is_empty() || loose.len() == n {
        return ranks;
    }
    let (eu_of, _) = axes(graph.direction);
    let extent = |i: usize| eu_of(graph.nodes[i].width, graph.nodes[i].height) + NODE_GAP;
    let top = (0..n)
        .filter(|&i| !loose.contains(&i))
        .map(|i| ranks[i])
        .max()
        .unwrap_or(0);
    let mut room = vec![0.0; top + 1];
    for i in (0..n).filter(|i| !loose.contains(i)) {
        room[ranks[i]] += extent(i);
    }
    for &i in &loose {
        let best = (0..=top)
            .step_by(minlen)
            .min_by(|&a, &b| room[a].total_cmp(&room[b]).then(a.cmp(&b)))
            .unwrap_or(0);
        ranks[i] = best;
        room[best] += extent(i);
    }
    ranks
}

/// The width and height of a box, as its extent across and along the
/// ranks.
type Extent = fn(f64, f64) -> f64;

/// The functions that give a box's extents across and along the ranks.
fn axes(direction: Direction) -> (Extent, Extent) {
    match direction {
        Direction::Down => (|w, _| w, |_, h| h),
        Direction::Right => (|_, h| h, |w, _| w),
    }
}

/// Each cluster's members, by index: its own boxes and those of the
/// clusters inside it.
fn cluster_members(graph: &Graph) -> Vec<Vec<usize>> {
    let ancestry = ancestry(graph);
    let mut members = vec![Vec::new(); graph.clusters.len()];
    for (index, node) in graph.nodes.iter().enumerate() {
        for &cluster in chain_of(&ancestry, node.cluster) {
            members[cluster].push(index);
        }
    }
    members
}

/// The pairs of boxes the ranks must keep in order, each edge's in a group
/// of its own: one pair for an edge between two boxes, and for an end at a
/// cluster, a pair for each of its members.
fn rank_pairs(graph: &Graph, members: &[Vec<usize>]) -> Vec<Vec<(usize, usize)>> {
    let expand = |end: End| match end {
        End::Node(index) => vec![index],
        End::Cluster(cluster) => members.get(cluster).cloned().unwrap_or_default(),
    };
    let mut groups = Vec::new();
    for edge in &graph.edges {
        let mut pairs = Vec::new();
        for a in expand(edge.from) {
            for b in expand(edge.to) {
                if a != b {
                    pairs.push((a, b));
                }
            }
        }
        groups.push(pairs);
    }
    groups
}

/// Each box's rank, from 0, from the pairs of each edge, `groups`.
fn assign_ranks(
    n: usize,
    groups: &[Vec<(usize, usize)>],
    minlen: usize,
    members: &[Vec<usize>],
) -> Vec<usize> {
    let dag = break_cycles(n, groups);
    let order = topological(n, &dag);
    let mut rank = vec![0usize; n];
    for &node in &order {
        for &(a, b) in &dag {
            if a == node {
                rank[b] = rank[b].max(rank[a] + minlen);
            }
        }
    }
    // A box with no edges in moves down next to its nearest successor.
    for &node in order.iter().rev() {
        let has_in = dag.iter().any(|&(_, b)| b == node);
        let lowest = dag
            .iter()
            .filter(|&&(a, _)| a == node)
            .map(|&(_, b)| rank[b])
            .min();
        if !has_in && let Some(lowest) = lowest {
            rank[node] = lowest - minlen;
        }
    }
    // The members of a cluster with no edges among them share a rank.
    let loose: Vec<&Vec<usize>> = members
        .iter()
        .filter(|list| {
            !list.is_empty()
                && !dag
                    .iter()
                    .any(|(a, b)| list.contains(a) && list.contains(b))
        })
        .collect();
    for _ in 0..=n {
        let mut changed = false;
        for list in &loose {
            let top = list.iter().map(|&m| rank[m]).max().unwrap_or(0);
            for &m in list.iter() {
                if rank[m] != top {
                    rank[m] = top;
                    changed = true;
                }
            }
        }
        for &node in &order {
            for &(a, b) in &dag {
                if a == node && rank[b] < rank[a] + minlen {
                    rank[b] = rank[a] + minlen;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let low = rank.iter().copied().min().unwrap_or(0);
    rank.iter().map(|r| r - low).collect()
}

/// The pairs of `groups`, each group one edge's, with the pairs that close
/// a cycle turned around. The edges between two boxes go first, through
/// [`turn_back_edges`]. Then an edge with an end at a cluster turns as a
/// whole when it would close a cycle, so that the other end keeps to one
/// side of all the cluster's members, and the edges inside the cluster
/// keep their way; only when neither way is free of cycles does each of
/// its pairs turn alone.
fn break_cycles(n: usize, groups: &[Vec<(usize, usize)>]) -> Vec<(usize, usize)> {
    let single: Vec<(usize, usize)> = groups
        .iter()
        .filter(|group| group.len() == 1)
        .map(|group| group[0])
        .collect();
    let mut dag = turn_back_edges(n, &single);
    for group in groups.iter().filter(|group| group.len() > 1) {
        let turned: Vec<(usize, usize)> = group.iter().map(|&(a, b)| (b, a)).collect();
        if acyclic(n, &dag, group) {
            dag.extend(group);
        } else if acyclic(n, &dag, &turned) {
            dag.extend(turned);
        } else {
            for &(a, b) in group {
                // A pair that closes a cycle has a path the other way, so
                // turned around it closes none.
                let pair = if acyclic(n, &dag, &[(a, b)]) {
                    (a, b)
                } else {
                    (b, a)
                };
                dag.push(pair);
            }
        }
    }
    dag
}

/// Whether `dag` with `extra` added has no cycle: Kahn's method takes
/// every box only when none sits on a cycle.
fn acyclic(n: usize, dag: &[(usize, usize)], extra: &[(usize, usize)]) -> bool {
    let all: Vec<(usize, usize)> = dag.iter().chain(extra).copied().collect();
    topological(n, &all).len() == n
}

/// `pairs` with each pair that closes a cycle turned around, found by a
/// depth-first search from each box in turn.
fn turn_back_edges(n: usize, pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut out: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for (index, &(a, _)) in pairs.iter().enumerate() {
        out[a].push((index, pairs[index].1));
    }
    // 0: not seen, 1: on the search's path, 2: done.
    let mut state = vec![0u8; n];
    let mut reversed = vec![false; pairs.len()];
    for start in 0..n {
        if state[start] != 0 {
            continue;
        }
        let mut stack = vec![(start, 0usize)];
        state[start] = 1;
        while let Some(top) = stack.last_mut() {
            let node = top.0;
            if let Some(&(pair, target)) = out[node].get(top.1) {
                top.1 += 1;
                match state[target] {
                    0 => {
                        state[target] = 1;
                        stack.push((target, 0));
                    }
                    1 => reversed[pair] = true,
                    _ => {}
                }
            } else {
                state[node] = 2;
                stack.pop();
            }
        }
    }
    pairs
        .iter()
        .zip(&reversed)
        .map(|(&(a, b), &turn)| if turn { (b, a) } else { (a, b) })
        .collect()
}

/// The boxes in an order where every pair of `dag` runs forward, by
/// Kahn's method, taking the lowest index first.
fn topological(n: usize, dag: &[(usize, usize)]) -> Vec<usize> {
    let mut incoming = vec![0usize; n];
    for &(_, b) in dag {
        incoming[b] += 1;
    }
    let mut ready: std::collections::BTreeSet<usize> =
        (0..n).filter(|&node| incoming[node] == 0).collect();
    let mut order = Vec::with_capacity(n);
    while let Some(node) = ready.pop_first() {
        order.push(node);
        for &(a, b) in dag {
            if a == node {
                incoming[b] -= 1;
                if incoming[b] == 0 {
                    ready.insert(b);
                }
            }
        }
    }
    order
}

/// An edge as the layout carries it: its items from its lower rank to its
/// higher, whether that runs against the edge, the item that holds its
/// label, and the boxes or frames it ends at.
#[derive(Clone, Debug, PartialEq)]
struct Chain {
    items: Vec<usize>,
    reversed: bool,
    label: Option<usize>,
    /// The ends, in the chain's order, as the edge gave them.
    ends: (End, End),
}

/// The chain of `edge`, adding its dummies to `items`.
fn make_chain(
    edge: &Edge,
    ranks: &[usize],
    members: &[Vec<usize>],
    items: &mut Vec<Item>,
    direction: Direction,
) -> Chain {
    // A frame's end stands on the member nearest the other end.
    let other_rank = |end: End| match end {
        End::Node(index) => Some(ranks[index]),
        End::Cluster(_) => None,
    };
    let pick = |end: End, toward: Option<usize>, last: bool| -> usize {
        match end {
            End::Node(index) => index,
            End::Cluster(cluster) => {
                let list = members.get(cluster).map(Vec::as_slice).unwrap_or(&[]);
                let key = |&&m: &&usize| -> (usize, usize) {
                    let distance = toward.map_or(
                        if last {
                            usize::MAX - ranks[m]
                        } else {
                            ranks[m]
                        },
                        |t| ranks[m].abs_diff(t),
                    );
                    (distance, m)
                };
                list.iter().min_by_key(key).copied().unwrap_or(0)
            }
        }
    };
    let a = pick(edge.from, other_rank(edge.to), true);
    let b = pick(edge.to, other_rank(edge.from), false);
    let reversed = ranks[a] > ranks[b];
    let (lo, hi, ends) = if reversed {
        (b, a, (edge.to, edge.from))
    } else {
        (a, b, (edge.from, edge.to))
    };
    let mut chain = vec![lo];
    let mut label = None;
    let (low, high) = (ranks[lo], ranks[hi]);
    let middle = low + (high - low) / 2;
    for rank in low + 1..high {
        let (eu, ev) = match (edge.label, rank == middle) {
            (Some((w, h)), true) => match direction {
                Direction::Down => (w, h),
                Direction::Right => (h, w),
            },
            _ => (2.0, 0.0),
        };
        if edge.label.is_some() && rank == middle {
            label = Some(items.len());
        }
        chain.push(items.len());
        items.push(Item {
            kind: Kind::Dummy,
            rank,
            eu,
            ev,
            cluster: None,
            beside: None,
        });
    }
    if lo != hi {
        chain.push(hi);
    } else if let Some((w, h)) = edge.label {
        // An edge from a box to itself: its label goes beside the box, past
        // the loop, after it unless a box already sits there.
        let (across, along) = match direction {
            Direction::Down => (w, h),
            Direction::Right => (h, w),
        };
        let taken = items
            .iter()
            .any(|item| item.kind != Kind::Dummy && item.beside == Some((lo, Side::After)));
        let side = if taken { Side::Before } else { Side::After };
        label = Some(items.len());
        items.push(Item {
            kind: Kind::Dummy,
            rank: low,
            eu: LOOP_ROOM + across,
            ev: along,
            cluster: items[lo].cluster,
            beside: Some((lo, side)),
        });
    }
    Chain {
        items: chain,
        reversed,
        label,
        ends,
    }
}

/// For each item, its neighbors in one adjacent rank, each with a weight.
type Links = Vec<Vec<(usize, f64)>>;

/// Each item's neighbors in the rank before it and in the rank after it,
/// with a weight that keeps long edges straight: 1 between boxes, 2
/// between a box and a dummy, 8 between dummies.
fn neighbors(items: &[Item], chains: &[Chain]) -> (Links, Links) {
    let mut up = vec![Vec::new(); items.len()];
    let mut down = vec![Vec::new(); items.len()];
    for chain in chains {
        for pair in chain.items.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if items[b].rank != items[a].rank + 1 {
                continue;
            }
            let dummies = [a, b]
                .iter()
                .filter(|&&i| items[i].kind == Kind::Dummy)
                .count();
            let weight = [1.0, 2.0, 8.0][dummies];
            down[a].push((b, weight));
            up[b].push((a, weight));
        }
    }
    (up, down)
}

/// The first order of each rank: the first by index, each later one by the
/// mean position of its neighbors before it. An item that sits beside
/// another is left out, for [`place_beside`].
fn initial_order(items: &[Item], up: &[Vec<(usize, f64)>], layers: &mut [Vec<usize>]) {
    for (index, item) in items.iter().enumerate() {
        if item.beside.is_none() {
            layers[item.rank].push(index);
        }
    }
    let mut position = vec![0.0f64; items.len()];
    for (rank, layer) in layers.iter_mut().enumerate() {
        if rank > 0 {
            let mut keyed: Vec<(f64, usize)> = layer
                .iter()
                .map(|&i| (mean(&up[i], &position).unwrap_or(f64::MAX), i))
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            *layer = keyed.into_iter().map(|(_, i)| i).collect();
        }
        for (at, &i) in layer.iter().enumerate() {
            position[i] = at as f64;
        }
    }
}

/// The weighted mean of `position` over `neighbors`, or `None` when there
/// are none.
fn mean(neighbors: &[(usize, f64)], position: &[f64]) -> Option<f64> {
    let total: f64 = neighbors.iter().map(|&(_, w)| w).sum();
    (total > 0.0).then(|| neighbors.iter().map(|&(i, w)| position[i] * w).sum::<f64>() / total)
}

/// Sorts each rank to cut the crossings, by barycenters, keeping the best
/// order any sweep found.
fn order(
    items: &[Item],
    up: &[Vec<(usize, f64)>],
    down: &[Vec<(usize, f64)>],
    ancestry: &[Vec<usize>],
    layers: &mut Vec<Vec<usize>>,
) {
    let mut best = layers.clone();
    let mut best_count = crossings(items, down, layers);
    for sweep in 0..SWEEPS {
        let downward = sweep % 2 == 0;
        let ranks: Vec<usize> = if downward {
            (1..layers.len()).collect()
        } else {
            (0..layers.len().saturating_sub(1)).rev().collect()
        };
        for rank in ranks {
            let position = positions(items.len(), layers);
            let toward = if downward { up } else { down };
            let mut keyed: Vec<(f64, usize)> = layers[rank]
                .iter()
                .map(|&i| (mean(&toward[i], &position).unwrap_or(position[i]), i))
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            layers[rank] = keep_clusters_together(items, &keyed, ancestry);
        }
        transpose(items, up, down, layers);
        let count = crossings(items, down, layers);
        if count < best_count {
            best_count = count;
            best = layers.clone();
        }
    }
    *layers = best;
}

/// Each item's index in its rank.
fn positions(count: usize, layers: &[Vec<usize>]) -> Vec<f64> {
    let mut position = vec![0.0; count];
    for layer in layers {
        for (at, &i) in layer.iter().enumerate() {
            position[i] = at as f64;
        }
    }
    position
}

/// The rank sorted by `keyed`, but with each cluster's boxes kept next to
/// one another, the innermost clusters first, then the clusters around
/// them, so a cluster inside another stays whole within it.
fn keep_clusters_together(
    items: &[Item],
    keyed: &[(f64, usize)],
    ancestry: &[Vec<usize>],
) -> Vec<usize> {
    let depth = ancestry.iter().map(Vec::len).max().unwrap_or(0);
    let mut keyed = keyed.to_vec();
    for level in (0..depth).rev() {
        // The cluster `level` steps in from the outermost around each box.
        let cluster_of = |i: usize| match items[i].kind {
            Kind::Real(_) => {
                let chain = chain_of(ancestry, items[i].cluster);
                chain.len().checked_sub(level + 1).map(|at| chain[at])
            }
            Kind::Dummy => None,
        };
        keyed = group_units(items, &keyed, cluster_of);
    }
    keyed.into_iter().map(|(_, i)| i).collect()
}

/// The rank sorted by `keyed`, with the boxes that `cluster_of` puts in one
/// cluster kept next to one another: each cluster becomes one unit, placed
/// at the mean key of its boxes, holding them and the dummies that sorted
/// between them. Each item comes back with its unit's key.
fn group_units(
    items: &[Item],
    keyed: &[(f64, usize)],
    cluster_of: impl Fn(usize) -> Option<usize>,
) -> Vec<(f64, usize)> {
    // Each cluster's first and last place in the sorted rank.
    let mut spans: Vec<(usize, usize, usize)> = Vec::new();
    for (at, &(_, i)) in keyed.iter().enumerate() {
        if let Some(c) = cluster_of(i) {
            match spans.iter_mut().find(|span| span.0 == c) {
                Some(span) => span.2 = at,
                None => spans.push((c, at, at)),
            }
        }
    }
    if spans.is_empty() {
        return keyed.to_vec();
    }
    // The unit each place goes into: its cluster's, a dummy's between a
    // cluster's first and last box, or its own.
    let mut unit_of: Vec<Option<usize>> = vec![None; keyed.len()];
    for (at, &(_, i)) in keyed.iter().enumerate() {
        unit_of[at] = match cluster_of(i) {
            Some(c) => Some(c),
            None if items[i].kind == Kind::Dummy => spans
                .iter()
                .find(|&&(_, first, last)| first < at && at < last)
                .map(|&(c, _, _)| c),
            None => None,
        };
    }
    let mut units: Vec<(f64, Vec<usize>)> = Vec::new();
    let mut placed: Vec<(usize, usize)> = Vec::new();
    for (at, &(key, i)) in keyed.iter().enumerate() {
        match unit_of[at] {
            Some(c) => match placed.iter().find(|&&(cluster, _)| cluster == c) {
                Some(&(_, unit)) => units[unit].1.push(i),
                None => {
                    placed.push((c, units.len()));
                    units.push((key, vec![i]));
                }
            },
            None => units.push((key, vec![i])),
        }
    }
    // A cluster's unit sorts by the mean key of its boxes.
    for &(c, unit) in &placed {
        let keys: Vec<f64> = keyed
            .iter()
            .filter(|&&(_, i)| cluster_of(i) == Some(c))
            .map(|&(key, _)| key)
            .collect();
        if !keys.is_empty() {
            units[unit].0 = keys.iter().sum::<f64>() / keys.len() as f64;
        }
    }
    units.sort_by(|a, b| a.0.total_cmp(&b.0));
    units
        .into_iter()
        .flat_map(|(key, list)| list.into_iter().map(move |i| (key, i)))
        .collect()
}

/// Puts each item that sits beside another into its rank, next to that
/// item on its side: the labels of edges from a box to itself first, then
/// the boxes, each further out than those already there.
fn place_beside(items: &[Item], layers: &mut [Vec<usize>]) {
    let dummies_first = items
        .iter()
        .enumerate()
        .filter(|(_, item)| item.kind == Kind::Dummy)
        .chain(
            items
                .iter()
                .enumerate()
                .filter(|(_, item)| item.kind != Kind::Dummy),
        );
    for (index, item) in dummies_first {
        let Some((target, side)) = item.beside else {
            continue;
        };
        let layer = &mut layers[item.rank];
        let Some(mut at) = layer.iter().position(|&i| i == target) else {
            layer.push(index);
            continue;
        };
        match side {
            Side::After => {
                at += 1;
                while at < layer.len() && items[layer[at]].beside == Some((target, side)) {
                    at += 1;
                }
            }
            Side::Before => {
                while at > 0 && items[layer[at - 1]].beside == Some((target, side)) {
                    at -= 1;
                }
            }
        }
        layer.insert(at, index);
    }
}

/// Swaps neighbors in each rank wherever that cuts the crossings with the
/// ranks on both sides, and keeps clusters whole.
fn transpose(
    items: &[Item],
    up: &[Vec<(usize, f64)>],
    down: &[Vec<(usize, f64)>],
    layers: &mut [Vec<usize>],
) {
    for _ in 0..4 {
        let mut improved = false;
        for rank in 0..layers.len() {
            for at in 0..layers[rank].len().saturating_sub(1) {
                let (a, b) = (layers[rank][at], layers[rank][at + 1]);
                let movable = |i: usize| match items[i].kind {
                    Kind::Real(_) => items[i].cluster,
                    Kind::Dummy => None,
                };
                if movable(a) != movable(b) {
                    continue;
                }
                let position = positions(items.len(), layers);
                let before = pair_crossings(a, b, up, down, &position);
                let after = pair_crossings(b, a, up, down, &position);
                if after < before {
                    layers[rank].swap(at, at + 1);
                    improved = true;
                }
            }
        }
        if !improved {
            break;
        }
    }
}

/// The crossings between the edges of `a` and those of `b` when `a` sits
/// just before `b`.
fn pair_crossings(
    a: usize,
    b: usize,
    up: &[Vec<(usize, f64)>],
    down: &[Vec<(usize, f64)>],
    position: &[f64],
) -> usize {
    let mut count = 0;
    for side in [up, down] {
        for &(x, _) in &side[a] {
            for &(y, _) in &side[b] {
                if position[x] > position[y] {
                    count += 1;
                }
            }
        }
    }
    count
}

/// The crossings of every pair of edges between neighboring ranks.
fn crossings(items: &[Item], down: &[Vec<(usize, f64)>], layers: &[Vec<usize>]) -> usize {
    let position = positions(items.len(), layers);
    let mut count = 0;
    for layer in layers {
        let edges: Vec<(f64, f64)> = layer
            .iter()
            .flat_map(|&a| down[a].iter().map(move |&(b, _)| (a, b)))
            .map(|(a, b)| (position[a], position[b]))
            .collect();
        for (at, &(a1, b1)) in edges.iter().enumerate() {
            for &(a2, b2) in &edges[at + 1..] {
                if (a1 - a2) * (b1 - b2) < 0.0 {
                    count += 1;
                }
            }
        }
    }
    count
}

/// For each item, the innermost cluster whose frame it sits in within its
/// rank: a box's own, an edge's label beside its box that box's, or for
/// another dummy, the innermost cluster around the boxes on both sides of
/// it.
fn owners(ctx: &Ctx, items: &[Item], layers: &[Vec<usize>]) -> Vec<Option<usize>> {
    let mut owner = vec![None; items.len()];
    for layer in layers {
        for (at, &i) in layer.iter().enumerate() {
            owner[i] = match items[i].kind {
                Kind::Real(_) => items[i].cluster,
                Kind::Dummy if items[i].beside.is_some() => items[i].cluster,
                Kind::Dummy => {
                    let before = layer[..at]
                        .iter()
                        .rev()
                        .find_map(|&j| real_cluster(items, j));
                    let after = layer[at + 1..].iter().find_map(|&j| real_cluster(items, j));
                    match (before, after) {
                        (Some(Some(x)), Some(Some(y))) => {
                            let around_y = chain_of(&ctx.ancestry, Some(y));
                            chain_of(&ctx.ancestry, Some(x))
                                .iter()
                                .find(|c| around_y.contains(c))
                                .copied()
                        }
                        _ => None,
                    }
                }
            };
        }
    }
    owner
}

/// The cluster of item `i`, when it is a box in one, as an `Option` of an
/// `Option`: `None` for a dummy, `Some(None)` for a box in no cluster.
fn real_cluster(items: &[Item], i: usize) -> Option<Option<usize>> {
    match items[i].kind {
        Kind::Real(_) => Some(items[i].cluster),
        Kind::Dummy => None,
    }
}

/// How much more a cluster's frame takes than its members: (start of `u`,
/// end of `u`, start of `v`, end of `v`), from [`pads`].
fn frame_pads(ctx: &Ctx, cluster: usize) -> (f64, f64, f64, f64) {
    let [a, b, c, d] = ctx.pads.get(cluster).copied().unwrap_or([0.0; 4]);
    (a, b, c, d)
}

/// The center of each rank along `v`, with room between ranks for the
/// frames that start and end there.
fn v_coordinates(
    ctx: &Ctx,
    items: &[Item],
    layers: &[Vec<usize>],
    members: &[Vec<usize>],
) -> Vec<f64> {
    let graph = ctx.graph;
    let count = layers.len();
    let band: Vec<f64> = layers
        .iter()
        .map(|layer| layer.iter().map(|&i| items[i].ev).fold(0.0, f64::max))
        .collect();
    let doubled = graph.edges.iter().any(|edge| edge.label.is_some());
    let base = if doubled { RANK_GAP / 2.0 } else { RANK_GAP };
    let mut gap = vec![base; count];
    // How far a cluster's frame reaches past its members in the rank `rank`,
    // on the side `side` of `v` in [`pads`], with the frames inside it.
    let reach = |cluster: usize, list: &[usize], rank: usize, side: usize| -> f64 {
        let own = ctx.pads.get(cluster).map_or(0.0, |pads| pads[side]);
        list.iter()
            .filter(|&&m| items[m].rank == rank)
            .map(|&m| inner_pads(ctx, items[m].cluster, cluster, side))
            .fold(0.0, f64::max)
            + own
    };
    for (cluster, list) in members.iter().enumerate() {
        let Some(first) = list.iter().map(|&m| items[m].rank).min() else {
            continue;
        };
        let last = list.iter().map(|&m| items[m].rank).max().unwrap_or(first);
        let (start, end) = (
            reach(cluster, list, first, 2),
            reach(cluster, list, last, 3),
        );
        if first > 0 {
            gap[first - 1] = gap[first - 1].max(start + FRAME_GAP);
        }
        gap[last] = gap[last].max(end + FRAME_GAP);
    }
    // Where frames end and start at the same gap, both need room.
    for (rank, slot) in gap.iter_mut().enumerate().take(count.saturating_sub(1)) {
        let ending: f64 = members
            .iter()
            .enumerate()
            .filter(|(_, list)| list.iter().map(|&m| items[m].rank).max() == Some(rank))
            .map(|(c, list)| reach(c, list, rank, 3))
            .fold(0.0, f64::max);
        let starting: f64 = members
            .iter()
            .enumerate()
            .filter(|(_, list)| list.iter().map(|&m| items[m].rank).min() == Some(rank + 1))
            .map(|(c, list)| reach(c, list, rank + 1, 2))
            .fold(0.0, f64::max);
        if ending > 0.0 && starting > 0.0 {
            *slot = slot.max(ending + starting + FRAME_GAP);
        }
    }
    let mut center = vec![0.0; count];
    for rank in 0..count {
        center[rank] = if rank == 0 {
            band[0] / 2.0
        } else {
            center[rank - 1] + band[rank - 1] / 2.0 + gap[rank - 1] + band[rank] / 2.0
        };
    }
    center
}

/// The space two neighbors in a rank keep between their centers.
fn separation(ctx: &Ctx, items: &[Item], owners: &[Option<usize>], a: usize, b: usize) -> f64 {
    let real = |i: usize| matches!(items[i].kind, Kind::Real(_));
    let gap = if real(a) && real(b) {
        NODE_GAP
    } else {
        DUMMY_GAP
    };
    let mut space = (items[a].eu + items[b].eu) / 2.0 + gap;
    if owners[a] != owners[b] {
        // Each frame around one and not the other lies between them.
        let around_a = chain_of(&ctx.ancestry, owners[a]);
        let around_b = chain_of(&ctx.ancestry, owners[b]);
        let mut crossed = false;
        for &c in around_a.iter().take_while(|c| !around_b.contains(c)) {
            space += frame_pads(ctx, c).1;
            crossed = true;
        }
        for &c in around_b.iter().take_while(|c| !around_a.contains(c)) {
            space += frame_pads(ctx, c).0;
            crossed = true;
        }
        if crossed {
            space += FRAME_GAP - gap.min(FRAME_GAP);
        }
    }
    space
}

/// Each item's center across the ranks, pulled toward its neighbors.
fn u_coordinates(
    ctx: &Ctx,
    items: &[Item],
    layers: &[Vec<usize>],
    owners: &[Option<usize>],
    up: &[Vec<(usize, f64)>],
    down: &[Vec<(usize, f64)>],
) -> Vec<f64> {
    let mut u = vec![0.0; items.len()];
    for layer in layers {
        let mut at = 0.0;
        for (index, &i) in layer.iter().enumerate() {
            if index > 0 {
                at += separation(ctx, items, owners, layer[index - 1], i);
            }
            u[i] = at;
        }
    }
    for round in 0..ROUNDS {
        let both = round >= ROUNDS - 4;
        let downward = round % 2 == 0;
        let ranks: Vec<usize> = if downward {
            (0..layers.len()).collect()
        } else {
            (0..layers.len()).rev().collect()
        };
        for rank in ranks {
            let layer = &layers[rank];
            let mut wanted = Vec::with_capacity(layer.len());
            for (at, &i) in layer.iter().enumerate() {
                // An item beside another keeps to its neighbor on that side.
                let toward = match items[i].beside {
                    Some((_, Side::After)) => at.checked_sub(1),
                    Some((_, Side::Before)) => Some(at + 1).filter(|&next| next < layer.len()),
                    None => None,
                };
                if let Some(next) = toward {
                    let j = layer[next];
                    let target = if next < at {
                        u[j] + separation(ctx, items, owners, j, i)
                    } else {
                        u[j] - separation(ctx, items, owners, i, j)
                    };
                    wanted.push((target, 1.0));
                    continue;
                }
                let mut pull: Vec<(usize, f64)> = Vec::new();
                if both || downward {
                    pull.extend_from_slice(&up[i]);
                }
                if both || !downward {
                    pull.extend_from_slice(&down[i]);
                }
                let total: f64 = pull.iter().map(|&(_, w)| w).sum();
                if total > 0.0 {
                    let target = pull.iter().map(|&(j, w)| u[j] * w).sum::<f64>() / total;
                    wanted.push((target, total));
                } else {
                    wanted.push((u[i], 0.05));
                }
            }
            let seps: Vec<f64> = layer
                .windows(2)
                .map(|pair| separation(ctx, items, owners, pair[0], pair[1]))
                .collect();
            let placed = fit_in_order(&wanted, &seps);
            for (&i, value) in layer.iter().zip(placed) {
                u[i] = value;
            }
        }
    }
    u
}

/// Positions as close as possible to `wanted`, each a target and a weight,
/// in least squares, that keep the order and at least `seps` between
/// neighbors: isotonic regression by pooling adjacent violators.
fn fit_in_order(wanted: &[(f64, f64)], seps: &[f64]) -> Vec<f64> {
    let mut offset = Vec::with_capacity(wanted.len());
    let mut sum = 0.0;
    for index in 0..wanted.len() {
        if index > 0 {
            sum += seps[index - 1];
        }
        offset.push(sum);
    }
    // Blocks of (total weight, weighted sum of targets, count).
    let mut blocks: Vec<(f64, f64, usize)> = Vec::new();
    for (index, &(target, weight)) in wanted.iter().enumerate() {
        let shifted = target - offset[index];
        blocks.push((weight, weight * shifted, 1));
        while blocks.len() > 1 {
            let last = blocks[blocks.len() - 1];
            let before = blocks[blocks.len() - 2];
            if before.1 / before.0 > last.1 / last.0 {
                blocks.pop();
                let merged = blocks.len() - 1;
                blocks[merged] = (before.0 + last.0, before.1 + last.1, before.2 + last.2);
            } else {
                break;
            }
        }
    }
    let mut out = Vec::with_capacity(wanted.len());
    for (weight, total, count) in blocks {
        for _ in 0..count {
            let index = out.len();
            out.push(total / weight + offset[index]);
        }
    }
    out
}

/// Moves the boxes that are not a cluster's members out of its frame, in
/// each rank its members span, pushing their neighbors along.
fn push_out_of_frames(
    ctx: &Ctx,
    items: &[Item],
    layers: &[Vec<usize>],
    owners: &[Option<usize>],
    members: &[Vec<usize>],
    u: &mut [f64],
) {
    for _ in 0..4 {
        let mut moved = false;
        for (cluster, list) in members.iter().enumerate() {
            let Some((lo, hi, first, last)) = frame_span(ctx, items, u, cluster, list) else {
                continue;
            };
            for layer in &layers[first..=last] {
                let inside = |i: usize| chain_of(&ctx.ancestry, owners[i]).contains(&cluster);
                let block: Vec<usize> = layer
                    .iter()
                    .enumerate()
                    .filter(|&(_, &i)| inside(i))
                    .map(|(at, _)| at)
                    .collect();
                for at in 0..layer.len() {
                    let i = layer[at];
                    let outsider = matches!(items[i].kind, Kind::Real(_)) && !inside(i);
                    let (left, right) = (u[i] - items[i].eu / 2.0, u[i] + items[i].eu / 2.0);
                    if !outsider || right <= lo - FRAME_GAP || left >= hi + FRAME_GAP {
                        continue;
                    }
                    let before = match (block.first(), block.last()) {
                        (Some(&f), _) if at < f => true,
                        (_, Some(&l)) if at > l => false,
                        _ => u[i] < (lo + hi) / 2.0,
                    };
                    moved = true;
                    if before {
                        u[i] = lo - FRAME_GAP - items[i].eu / 2.0;
                        for back in (0..at).rev() {
                            let (j, k) = (layer[back], layer[back + 1]);
                            let limit = u[k] - separation(ctx, items, owners, j, k);
                            u[j] = u[j].min(limit);
                        }
                    } else {
                        u[i] = hi + FRAME_GAP + items[i].eu / 2.0;
                        for ahead in at + 1..layer.len() {
                            let (j, k) = (layer[ahead - 1], layer[ahead]);
                            let limit = u[j] + separation(ctx, items, owners, j, k);
                            u[k] = u[k].max(limit);
                        }
                    }
                }
            }
        }
        if !moved {
            break;
        }
    }
}

/// A cluster's frame across the ranks, `lo` to `hi`, around its members and
/// the frames inside it, and the first and last ranks of its members, or
/// `None` when it has none.
fn frame_span(
    ctx: &Ctx,
    items: &[Item],
    u: &[f64],
    cluster: usize,
    list: &[usize],
) -> Option<(f64, f64, usize, usize)> {
    let first = list.iter().map(|&m| items[m].rank).min()?;
    let last = list.iter().map(|&m| items[m].rank).max()?;
    let (start, end, _, _) = frame_pads(ctx, cluster);
    let lo = list
        .iter()
        .map(|&m| u[m] - items[m].eu / 2.0 - inner_pads(ctx, items[m].cluster, cluster, 0))
        .fold(f64::MAX, f64::min)
        - start;
    let hi = list
        .iter()
        .map(|&m| u[m] + items[m].eu / 2.0 + inner_pads(ctx, items[m].cluster, cluster, 1))
        .fold(f64::MIN, f64::max)
        + end;
    Some((lo, hi, first, last))
}

/// A rectangle given along the axes: its start and size across the ranks
/// (`u`) and along them (`v`).
fn rect_of(direction: Direction, u0: f64, v0: f64, eu: f64, ev: f64) -> Rect {
    match direction {
        Direction::Down => Rect {
            x: u0,
            y: v0,
            w: eu,
            h: ev,
        },
        Direction::Right => Rect {
            x: v0,
            y: u0,
            w: ev,
            h: eu,
        },
    }
}

/// A point given along the axes.
fn point_of(direction: Direction, u: f64, v: f64) -> Point {
    match direction {
        Direction::Down => Point { x: u, y: v },
        Direction::Right => Point { x: v, y: u },
    }
}

/// A route along the axes: its points as (`u`, `v`), and its label's center.
type AxisRoute = (Vec<(f64, f64)>, Option<(f64, f64)>);

/// The boxes, frames and routes, moved so the drawing starts at the margin.
fn finish(
    ctx: &Ctx,
    items: &[Item],
    chains: &[Chain],
    members: &[Vec<usize>],
    u: &[f64],
    v: &[f64],
) -> Layout {
    let graph = ctx.graph;
    let direction = graph.direction;
    let center_v = |i: usize| v[items[i].rank];
    // Frames, along the axes: (u0, v0, eu, ev).
    let frames: Vec<Option<(f64, f64, f64, f64)>> = members
        .iter()
        .enumerate()
        .map(|(cluster, list)| {
            let (lo, hi, _, _) = frame_span(ctx, items, u, cluster, list)?;
            let (_, _, start, end) = frame_pads(ctx, cluster);
            let top = list
                .iter()
                .map(|&m| {
                    center_v(m) - items[m].ev / 2.0 - inner_pads(ctx, items[m].cluster, cluster, 2)
                })
                .fold(f64::MAX, f64::min)
                - start;
            let bottom = list
                .iter()
                .map(|&m| {
                    center_v(m) + items[m].ev / 2.0 + inner_pads(ctx, items[m].cluster, cluster, 3)
                })
                .fold(f64::MIN, f64::max)
                + end;
            Some((lo, top, hi - lo, bottom - top))
        })
        .collect();

    // Ports: where each chain leaves its first item and enters its last.
    let mut routes: Vec<AxisRoute> = Vec::new();
    let mut ports: Vec<Vec<(usize, bool, f64)>> = vec![Vec::new(); items.len()];
    for (index, chain) in chains.iter().enumerate() {
        if chain.items.len() >= 2 {
            let first = chain.items[0];
            let last = chain.items[chain.items.len() - 1];
            let next = chain.items[1];
            let prev = chain.items[chain.items.len() - 2];
            if items[last].rank > items[first].rank {
                ports[first].push((index, true, u[next]));
                ports[last].push((index, false, u[prev]));
            }
        }
    }
    let mut port_u: Vec<(Option<f64>, Option<f64>)> = vec![(None, None); chains.len()];
    for (item, list) in ports.iter().enumerate() {
        for outgoing in [true, false] {
            let mut side: Vec<(usize, f64)> = list
                .iter()
                .filter(|&&(_, out, _)| out == outgoing)
                .map(|&(chain, _, toward)| (chain, toward))
                .collect();
            side.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
            let count = side.len();
            let spread = (items[item].eu - 2.0 * PORT_GAP)
                .max(0.0)
                .min(PORT_GAP * (count.saturating_sub(1)) as f64);
            for (at, &(chain, _)) in side.iter().enumerate() {
                let offset = if count > 1 {
                    -spread / 2.0 + spread * at as f64 / (count - 1) as f64
                } else {
                    0.0
                };
                let value = u[item] + offset;
                if outgoing {
                    port_u[chain].0 = Some(value);
                } else {
                    port_u[chain].1 = Some(value);
                }
            }
        }
    }
    for (index, chain) in chains.iter().enumerate() {
        let first = chain.items[0];
        let last = chain.items[chain.items.len() - 1];
        let mut points: Vec<(f64, f64)> = Vec::new();
        let mut loop_label = None;
        if chain.items.len() == 1 {
            // A box's edge to itself: a loop out of its far side, or out of
            // the side its label takes, with the label past the loop.
            let sign = match chain.label.and_then(|i| items[i].beside) {
                Some((_, Side::Before)) => -1.0,
                Some((_, Side::After)) | None => 1.0,
            };
            let (uu, vv) = (u[first] + sign * items[first].eu / 2.0, center_v(first));
            points.extend([
                (uu, vv - 8.0),
                (uu + sign * LOOP_REACH, vv - 12.0),
                (uu + sign * LOOP_REACH, vv + 12.0),
                (uu, vv + 8.0),
            ]);
            loop_label = chain.label.map(|i| {
                let across = items[i].eu - LOOP_ROOM;
                (
                    uu + sign * (DUMMY_GAP + LOOP_ROOM + across / 2.0),
                    center_v(i),
                )
            });
        } else if items[first].rank == items[last].rank {
            // Two boxes in one rank: from the facing sides.
            let (a, b) = if u[first] < u[last] {
                (first, last)
            } else {
                (last, first)
            };
            points.push((u[a] + items[a].eu / 2.0, center_v(a)));
            points.push((u[b] - items[b].eu / 2.0, center_v(b)));
            if a != first {
                points.reverse();
            }
        } else {
            let start = port_u[index].0.unwrap_or(u[first]);
            let end = port_u[index].1.unwrap_or(u[last]);
            points.push((start, center_v(first) + items[first].ev / 2.0));
            for &dummy in &chain.items[1..chain.items.len() - 1] {
                points.push((u[dummy], center_v(dummy)));
            }
            points.push((end, center_v(last) - items[last].ev / 2.0));
            // An end at a frame meets the frame's side instead of the box.
            if let End::Cluster(c) = chain.ends.0
                && let Some(Some((u0, v0, eu, ev))) = frames.get(c)
            {
                points[0] = (
                    points[0].0.clamp(u0 + PORT_GAP, u0 + eu - PORT_GAP),
                    v0 + ev,
                );
            }
            if let End::Cluster(c) = chain.ends.1
                && let Some(Some((u0, v0, eu, _))) = frames.get(c)
            {
                let at = points.len() - 1;
                points[at] = (points[at].0.clamp(u0 + PORT_GAP, u0 + eu - PORT_GAP), *v0);
            }
        }
        let label = loop_label
            .or_else(|| chain.label.map(|i| (u[i], center_v(i))))
            .or_else(|| {
                graph.edges[index].label.map(|_| {
                    let a = points[0];
                    let b = points[points.len() - 1];
                    ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
                })
            });
        if chain.reversed {
            points.reverse();
        }
        routes.push((points, label));
    }

    // Shift everything to start at the margin.
    let mut low_u = f64::MAX;
    let mut low_v = f64::MAX;
    let mut high_u = f64::MIN;
    let mut high_v = f64::MIN;
    let mut extend = |uu: f64, vv: f64, eu: f64, ev: f64| {
        low_u = low_u.min(uu - eu / 2.0);
        high_u = high_u.max(uu + eu / 2.0);
        low_v = low_v.min(vv - ev / 2.0);
        high_v = high_v.max(vv + ev / 2.0);
    };
    for (i, item) in items.iter().enumerate() {
        extend(u[i], center_v(i), item.eu, item.ev);
    }
    for frame in frames.iter().flatten() {
        extend(
            frame.0 + frame.2 / 2.0,
            frame.1 + frame.3 / 2.0,
            frame.2,
            frame.3,
        );
    }
    for (points, _) in &routes {
        for &(pu, pv) in points {
            extend(pu, pv, 0.0, 0.0);
        }
    }
    if low_u > high_u {
        (low_u, high_u, low_v, high_v) = (0.0, 0.0, 0.0, 0.0);
    }
    let shift_u = MARGIN - low_u;
    let shift_v = MARGIN - low_v;
    let nodes = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, _)| {
            rect_of(
                direction,
                u[i] - items[i].eu / 2.0 + shift_u,
                center_v(i) - items[i].ev / 2.0 + shift_v,
                items[i].eu,
                items[i].ev,
            )
        })
        .collect();
    let clusters = frames
        .iter()
        .map(|frame| match frame {
            Some((u0, v0, eu, ev)) => rect_of(direction, u0 + shift_u, v0 + shift_v, *eu, *ev),
            None => Rect {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            },
        })
        .collect();
    let edges = routes
        .into_iter()
        .map(|(points, label)| Route {
            points: points
                .into_iter()
                .map(|(pu, pv)| point_of(direction, pu + shift_u, pv + shift_v))
                .collect(),
            label: label.map(|(lu, lv)| point_of(direction, lu + shift_u, lv + shift_v)),
        })
        .collect();
    let (width, height) = match direction {
        Direction::Down => (high_u - low_u + 2.0 * MARGIN, high_v - low_v + 2.0 * MARGIN),
        Direction::Right => (high_v - low_v + 2.0 * MARGIN, high_u - low_u + 2.0 * MARGIN),
    };
    Layout {
        nodes,
        edges,
        clusters,
        ranks: items
            .iter()
            .take(graph.nodes.len())
            .map(|item| item.rank)
            .collect(),
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(width: f64, height: f64) -> Node {
        Node {
            width,
            height,
            cluster: None,
            beside: None,
        }
    }

    fn edge(from: usize, to: usize) -> Edge {
        Edge {
            from: End::Node(from),
            to: End::Node(to),
            label: None,
        }
    }

    /// Checks that no two boxes overlap, every box and route lies inside
    /// the drawing, every frame holds its members, those of the clusters
    /// inside it too, and no other box, and a frame inside another lies
    /// below the other's title.
    fn check(graph: &Graph, layout: &Layout) {
        let ancestry = ancestry(graph);
        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            w: layout.width,
            h: layout.height,
        };
        for (a, ra) in layout.nodes.iter().enumerate() {
            assert!(bounds.contains(ra), "node {a} {ra:?} outside {bounds:?}");
            for (b, rb) in layout.nodes.iter().enumerate().skip(a + 1) {
                assert!(!ra.overlaps(rb), "nodes {a} {ra:?} and {b} {rb:?} overlap");
            }
        }
        for route in &layout.edges {
            for point in &route.points {
                assert!(
                    point.x >= 0.0
                        && point.y >= 0.0
                        && point.x <= layout.width
                        && point.y <= layout.height,
                    "{point:?} outside"
                );
            }
        }
        for (index, node) in graph.nodes.iter().enumerate() {
            for &c in chain_of(&ancestry, node.cluster) {
                assert!(
                    layout.clusters[c].contains(&layout.nodes[index]),
                    "frame {c} {:?} misses node {index} {:?}",
                    layout.clusters[c],
                    layout.nodes[index]
                );
            }
        }
        for (c, cluster) in graph.clusters.iter().enumerate() {
            if let Some(parent) = cluster.parent {
                let (inner, outer) = (layout.clusters[c], layout.clusters[parent]);
                assert!(
                    outer.contains(&inner),
                    "frame {c} {inner:?} outside {outer:?}"
                );
                assert!(
                    inner.y >= outer.y + graph.clusters[parent].title.1,
                    "frame {c} {inner:?} on the title of {outer:?}"
                );
            }
        }
        for (c, frame) in layout.clusters.iter().enumerate() {
            for (index, node) in graph.nodes.iter().enumerate() {
                if !chain_of(&ancestry, node.cluster).contains(&c) {
                    assert!(
                        !frame.overlaps(&layout.nodes[index]),
                        "frame {c} {frame:?} covers outsider {index} {:?}",
                        layout.nodes[index]
                    );
                }
            }
        }
    }

    #[test]
    fn ranks_follow_the_edges_of_a_dag() {
        let graph = Graph {
            direction: Direction::Down,
            nodes: vec![node(40.0, 20.0); 5],
            edges: vec![edge(0, 1), edge(1, 2), edge(0, 2), edge(3, 2), edge(2, 4)],
            clusters: Vec::new(),
        };
        let layout = layout(&graph);
        assert_eq!(layout.ranks, [0, 1, 2, 1, 3]);
        for e in &graph.edges {
            let (End::Node(a), End::Node(b)) = (e.from, e.to) else {
                unreachable!()
            };
            assert!(layout.ranks[a] < layout.ranks[b]);
            assert!(layout.nodes[a].bottom() < layout.nodes[b].y);
        }
        check(&graph, &layout);
    }

    #[test]
    fn a_source_moves_down_next_to_its_successor() {
        let graph = Graph {
            direction: Direction::Down,
            nodes: vec![node(40.0, 20.0); 4],
            edges: vec![edge(0, 1), edge(1, 2), edge(3, 2)],
            clusters: Vec::new(),
        };
        assert_eq!(layout(&graph).ranks, [0, 1, 2, 1]);
    }

    #[test]
    fn a_cycle_is_broken_and_its_edges_still_run_between_their_ends() {
        let graph = Graph {
            direction: Direction::Down,
            nodes: vec![node(40.0, 20.0); 3],
            edges: vec![edge(0, 1), edge(1, 2), edge(2, 0)],
            clusters: Vec::new(),
        };
        let layout = layout(&graph);
        assert_eq!(layout.ranks, [0, 1, 2]);
        // The edge that closes the cycle still starts at node 2.
        let back = &layout.edges[2].points;
        let first = back.first().unwrap();
        let last = back.last().unwrap();
        assert!((first.y - layout.nodes[2].y).abs() < 0.01, "{back:?}");
        assert!((last.y - layout.nodes[0].bottom()).abs() < 0.01, "{back:?}");
        check(&graph, &layout);
    }

    #[test]
    fn labels_get_a_rank_of_their_own_between_the_ends() {
        let graph = Graph {
            direction: Direction::Down,
            nodes: vec![node(40.0, 20.0); 2],
            edges: vec![Edge {
                label: Some((60.0, 16.0)),
                ..edge(0, 1)
            }],
            clusters: Vec::new(),
        };
        let layout = layout(&graph);
        assert_eq!(layout.ranks, [0, 2]);
        let label = layout.edges[0].label.unwrap();
        assert!(label.y - 8.0 > layout.nodes[0].bottom());
        assert!(label.y + 8.0 < layout.nodes[1].y);
        check(&graph, &layout);
    }

    #[test]
    fn right_runs_the_ranks_from_left_to_right() {
        let graph = Graph {
            direction: Direction::Right,
            nodes: vec![node(80.0, 30.0); 3],
            edges: vec![edge(0, 1), edge(0, 2)],
            clusters: Vec::new(),
        };
        let layout = layout(&graph);
        assert!(layout.nodes[0].right() < layout.nodes[1].x);
        assert!(layout.nodes[0].right() < layout.nodes[2].x);
        assert_eq!(layout.nodes[1].x, layout.nodes[2].x);
        check(&graph, &layout);
    }

    #[test]
    fn frames_hold_their_members_and_keep_others_out() {
        let mut nodes = vec![node(60.0, 30.0); 6];
        nodes[1].cluster = Some(0);
        nodes[2].cluster = Some(0);
        nodes[3].cluster = Some(0);
        let graph = Graph {
            direction: Direction::Down,
            nodes,
            edges: vec![
                edge(0, 1),
                edge(1, 2),
                edge(0, 4),
                edge(4, 5),
                edge(3, 5),
                edge(1, 3),
            ],
            clusters: vec![Cluster {
                title: (50.0, 20.0),
                parent: None,
            }],
        };
        let layout = layout(&graph);
        check(&graph, &layout);
    }

    #[test]
    fn members_with_no_edges_among_them_share_a_rank() {
        let mut nodes = vec![node(60.0, 30.0); 4];
        nodes[1].cluster = Some(0);
        nodes[2].cluster = Some(0);
        let graph = Graph {
            direction: Direction::Down,
            nodes,
            edges: vec![edge(0, 1), edge(0, 3), edge(3, 2)],
            clusters: vec![Cluster {
                title: (50.0, 20.0),
                parent: None,
            }],
        };
        let layout = layout(&graph);
        assert_eq!(layout.ranks, [0, 2, 2, 1]);
        check(&graph, &layout);
    }

    #[test]
    fn an_edge_may_end_at_a_frame() {
        let mut nodes = vec![node(60.0, 30.0); 3];
        nodes[0].cluster = Some(0);
        nodes[1].cluster = Some(0);
        let graph = Graph {
            direction: Direction::Down,
            nodes,
            edges: vec![
                edge(0, 1),
                Edge {
                    from: End::Cluster(0),
                    to: End::Node(2),
                    label: None,
                },
            ],
            clusters: vec![Cluster {
                title: (50.0, 20.0),
                parent: None,
            }],
        };
        let layout = layout(&graph);
        assert_eq!(layout.ranks, [0, 1, 2]);
        let start = layout.edges[1].points[0];
        assert!((start.y - layout.clusters[0].bottom()).abs() < 0.01);
        check(&graph, &layout);
    }

    #[test]
    fn a_box_with_no_edges_joins_the_emptiest_rank() {
        let graph = Graph {
            direction: Direction::Down,
            nodes: vec![node(60.0, 30.0); 4],
            edges: vec![edge(0, 2), edge(1, 2)],
            clusters: Vec::new(),
        };
        let layout = layout(&graph);
        assert_eq!(layout.ranks, [0, 0, 1, 1]);
        check(&graph, &layout);
        // With nothing but loose boxes, they share the first rank.
        let graph = Graph {
            edges: Vec::new(),
            ..graph
        };
        assert_eq!(super::layout(&graph).ranks, [0, 0, 0, 0]);
    }

    #[test]
    fn parts_that_share_no_edge_sit_side_by_side() {
        let graph = Graph {
            direction: Direction::Down,
            nodes: vec![node(60.0, 30.0); 5],
            edges: vec![edge(0, 1), edge(2, 3)],
            clusters: Vec::new(),
        };
        assert_eq!(parts(&graph), [vec![0, 1, 4], vec![2, 3]]);
        let layout = layout(&graph);
        // The loose box 4 joins the first part, in the first of its two
        // equally full ranks.
        assert_eq!(layout.ranks, [0, 1, 0, 1, 0]);
        // The second part starts to the right of the first, at the top.
        assert!(layout.nodes[2].x > layout.nodes[0].right());
        assert_eq!(layout.nodes[2].y, layout.nodes[0].y);
        assert_eq!(
            layout.edges[1].points.first().unwrap().y,
            layout.nodes[2].bottom()
        );
        check(&graph, &layout);
        let right = Graph {
            direction: Direction::Right,
            ..graph
        };
        let layout = super::layout(&right);
        assert!(layout.nodes[2].y > layout.nodes[0].bottom());
        check(&right, &layout);
    }

    #[test]
    fn a_cluster_inside_another_sits_in_its_frame_below_its_title() {
        for direction in [Direction::Down, Direction::Right] {
            let mut nodes = vec![node(40.0, 20.0); 4];
            nodes[1].cluster = Some(1);
            nodes[2].cluster = Some(1);
            nodes[3].cluster = Some(0);
            let graph = Graph {
                direction,
                nodes,
                edges: vec![edge(0, 1), edge(1, 2), edge(2, 3)],
                clusters: vec![
                    Cluster {
                        title: (200.0, 22.0),
                        parent: None,
                    },
                    Cluster {
                        title: (60.0, 22.0),
                        parent: Some(0),
                    },
                ],
            };
            let layout = layout(&graph);
            assert_eq!(layout.ranks, [0, 1, 2, 3], "{direction:?}");
            let (outer, inner) = (layout.clusters[0], layout.clusters[1]);
            // Each frame takes its own padding and title band around the
            // one inside it: 14 + 22 above, 14 below.
            assert!(
                (inner.y - outer.y - (FRAME_PAD + 22.0)).abs() < 1e-9,
                "{direction:?}: {inner:?} in {outer:?}"
            );
            assert!(
                outer.w >= 200.0 + 2.0 * TITLE_INSET,
                "{direction:?}: {outer:?}"
            );
            check(&graph, &layout);
        }
    }

    #[test]
    fn a_box_beside_another_takes_its_rank_and_sits_next_to_it() {
        for (direction, side) in [
            (Direction::Down, Side::After),
            (Direction::Down, Side::Before),
            (Direction::Right, Side::After),
        ] {
            let mut nodes = vec![node(40.0, 20.0); 3];
            nodes[2] = Node {
                beside: Some((1, side)),
                ..node(80.0, 30.0)
            };
            let graph = Graph {
                direction,
                nodes,
                edges: vec![edge(0, 1)],
                clusters: Vec::new(),
            };
            let layout = layout(&graph);
            assert_eq!(layout.ranks, [0, 1, 1], "{direction:?} {side:?}");
            let (target, beside) = (layout.nodes[1], layout.nodes[2]);
            let (gap, centers) = match (direction, side) {
                (Direction::Down, Side::After) => (
                    beside.x - target.right(),
                    beside.center().y - target.center().y,
                ),
                (Direction::Down, Side::Before) => (
                    target.x - beside.right(),
                    beside.center().y - target.center().y,
                ),
                (Direction::Right, _) => (
                    beside.y - target.bottom(),
                    beside.center().x - target.center().x,
                ),
            };
            assert_eq!(
                gap, NODE_GAP,
                "{direction:?} {side:?}: {target:?} {beside:?}"
            );
            assert_eq!(
                centers, 0.0,
                "{direction:?} {side:?}: {target:?} {beside:?}"
            );
            check(&graph, &layout);
        }
    }

    #[test]
    fn a_labeled_loop_puts_its_label_past_the_loop_on_the_free_side() {
        for taken in [false, true] {
            let mut nodes = vec![node(60.0, 30.0)];
            if taken {
                nodes.push(Node {
                    beside: Some((0, Side::After)),
                    ..node(50.0, 30.0)
                });
            }
            let graph = Graph {
                direction: Direction::Down,
                nodes,
                edges: vec![Edge {
                    label: Some((70.0, 16.0)),
                    ..edge(0, 0)
                }],
                clusters: Vec::new(),
            };
            let layout = layout(&graph);
            let rect = layout.nodes[0];
            let route = &layout.edges[0];
            let label = route.label.unwrap();
            // The loop leaves the side its label takes, after the box
            // unless a box sits there, and the label sits past the loop.
            let (side, sign) = if taken {
                (rect.x, -1.0)
            } else {
                (rect.right(), 1.0)
            };
            assert_eq!(route.points[0].x, side, "{taken}: {route:?}");
            assert_eq!(
                route.points[1].x,
                side + sign * LOOP_REACH,
                "{taken}: {route:?}"
            );
            assert_eq!(
                label,
                Point {
                    x: side + sign * (DUMMY_GAP + LOOP_ROOM + 35.0),
                    y: rect.center().y,
                },
                "{taken}"
            );
            let label_box = Rect {
                x: label.x - 35.0,
                y: label.y - 8.0,
                w: 70.0,
                h: 16.0,
            };
            for other in &layout.nodes {
                assert!(
                    !label_box.overlaps(other),
                    "{taken}: {label_box:?} on {other:?}"
                );
            }
            let bounds = Rect {
                x: 0.0,
                y: 0.0,
                w: layout.width,
                h: layout.height,
            };
            assert!(bounds.contains(&label_box), "{taken}: {label_box:?}");
            check(&graph, &layout);
        }
    }

    #[test]
    fn an_edge_at_a_cluster_turns_as_a_whole_to_break_a_cycle() {
        // 0 runs to and from cluster 0, whose 2 runs to 1, and so does 3.
        // Turning the pairs one at a time put 2, the cluster's first box,
        // below 1 and 3.
        let mut nodes = vec![node(40.0, 20.0); 4];
        nodes[1].cluster = Some(0);
        nodes[2].cluster = Some(0);
        let at_cluster = |from: End, to: End| Edge {
            from,
            to,
            label: None,
        };
        let graph = Graph {
            direction: Direction::Down,
            nodes,
            edges: vec![
                edge(2, 1),
                at_cluster(End::Node(0), End::Cluster(0)),
                at_cluster(End::Cluster(0), End::Node(0)),
                at_cluster(End::Cluster(0), End::Node(3)),
                at_cluster(End::Node(3), End::Cluster(0)),
            ],
            clusters: vec![Cluster {
                title: (40.0, 22.0),
                parent: None,
            }],
        };
        let layout = layout(&graph);
        assert_eq!(layout.ranks, [0, 2, 1, 3]);
        check(&graph, &layout);
    }

    #[test]
    fn a_frame_is_as_wide_as_its_title() {
        for direction in [Direction::Down, Direction::Right] {
            let mut nodes = vec![node(40.0, 20.0); 2];
            nodes[0].cluster = Some(0);
            let graph = Graph {
                direction,
                nodes,
                edges: vec![edge(0, 1)],
                clusters: vec![Cluster {
                    title: (200.0, 20.0),
                    parent: None,
                }],
            };
            let layout = layout(&graph);
            assert!(
                layout.clusters[0].w >= 200.0 + 2.0 * TITLE_INSET,
                "{direction:?}: {:?}",
                layout.clusters[0]
            );
            check(&graph, &layout);
        }
    }

    #[test]
    fn isotonic_fit_keeps_order_and_spacing() {
        let placed = fit_in_order(&[(10.0, 1.0), (0.0, 1.0), (50.0, 1.0)], &[20.0, 20.0]);
        assert_eq!(placed, [-5.0, 15.0, 50.0]);
        let placed = fit_in_order(&[(0.0, 1.0)], &[]);
        assert_eq!(placed, [0.0]);
    }
}
