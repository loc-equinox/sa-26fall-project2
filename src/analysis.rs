use std::collections::{BTreeMap, BTreeSet};

use crate::ast::LockId;
use crate::cfg::{Cfg, Node, NodeId, ThreadId};

pub type LockSet = BTreeSet<LockId>;
/// Indexed by held lock. Each successor is a lock requested while holding it.
pub type LockGraph = Vec<LockSet>;

/// Indexed by held lock. A request can have several possible waiting threads.
pub type ThreadEdges = Vec<BTreeSet<(LockId, ThreadId)>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Request<'a> {
    target: LockId,
    thread: ThreadId,
    /// Locks necessarily held when this particular order edge is taken.
    required: &'a LockSet,
}

pub struct Analysis {
    /// May-held locks before each CFG node.
    pub held_before: Vec<LockSet>,
    /// Unfiltered order edges, including mutually exclusive requests.
    pub lock_graph: LockGraph,
    pub thread_edges: ThreadEdges,
    /// The waiters are distinct and their required lock sets are disjoint.
    /// The first lock is repeated at the end of the witness.
    pub cycle: Option<Vec<LockId>>,
}

pub fn analyze(cfg: &Cfg) -> Analysis {
    let states = compute_held_sets(cfg);
    let requests = build_lock_graph(cfg, &states);
    // Keep the original projections for callers. Cycle search also needs
    // the different guard sets possible at separate sites in one thread.
    let thread_edges: ThreadEdges = requests
        .iter()
        .map(|edges| edges.iter().map(|e| (e.target, e.thread)).collect())
        .collect();
    let lock_graph = thread_edges
        .iter()
        .map(|edges| edges.iter().map(|&(lock, _)| lock).collect())
        .collect();
    let cycle = find_cycle(&lock_graph, &requests);
    let held_before = states
        .into_iter()
        .map(|state| {
            let mut may = state.must;
            may.extend(state.conditional.into_keys());
            may
        })
        .collect();
    Analysis {
        held_before,
        lock_graph,
        thread_edges,
        cycle,
    }
}

/// At each program point, a lock is either always held, conditionally
/// held, or absent. For an optional lock A, conditional[A] is the set of
/// locks guaranteed on paths holding A, including A itself.
#[derive(Clone, Default)]
struct Held {
    must: LockSet,
    conditional: BTreeMap<LockId, LockSet>,
}

impl Held {
    fn requirements(&self) -> impl Iterator<Item = (LockId, &LockSet)> {
        self.must
            .iter()
            .map(|&lock| (lock, &self.must))
            .chain(self.conditional.iter().map(|(&lock, set)| (lock, set)))
    }

    fn acquire(&mut self, lock: LockId) {
        self.must.insert(lock);
        self.conditional.remove(&lock);
        for required in self.conditional.values_mut() {
            required.insert(lock);
        }
    }

    fn release(&mut self, lock: LockId) {
        self.must.remove(&lock);
        self.conditional.remove(&lock);
        for required in self.conditional.values_mut() {
            required.remove(&lock);
        }
    }

    fn join(&mut self, other: &Self) {
        // Preserve the previous guarantees for locks becoming optional.
        for &lock in self.must.difference(&other.must) {
            self.conditional.insert(lock, self.must.clone());
        }
        self.must.retain(|lock| other.must.contains(lock));
        // Only predecessors holding the source lock constrain its guards.
        for (lock, required) in other.requirements() {
            if !self.must.contains(&lock) {
                self.conditional
                    .entry(lock)
                    .and_modify(|set| set.retain(|guard| required.contains(guard)))
                    .or_insert_with(|| required.clone());
            }
        }
    }
}

fn compute_held_sets(cfg: &Cfg) -> Vec<Held> {
    let mut inputs = vec![None; cfg.nodes().len()];
    for (id, &node) in cfg.nodes().iter().enumerate().rev() {
        // Descending IDs are topological. None means no incoming edge yet,
        // which is different from a predecessor holding no locks.
        let (successors, current) = inputs.split_at_mut(id);
        let held = current[0].get_or_insert_with(Held::default);
        let mut send = |next: NodeId, out: Held| match &mut successors[next] {
            Some(input) => input.join(&out),
            slot @ None => *slot = Some(out),
        };
        match node {
            Node::Exit => {}
            Node::Acquire { lock, next } => {
                let mut out = held.clone();
                out.acquire(lock);
                send(next, out);
            }
            Node::Release { lock, next } => {
                let mut out = held.clone();
                out.release(lock);
                send(next, out);
            }
            Node::Choice {
                then_entry,
                else_entry,
            } => {
                send(then_entry, held.clone());
                send(else_entry, held.clone());
            }
            Node::Fork {
                parent_next,
                child_entry,
            } => {
                send(parent_next, held.clone());
                send(child_entry, Held::default());
            }
        }
    }
    inputs.into_iter().map(Option::unwrap).collect()
}

fn build_lock_graph<'a>(cfg: &Cfg, states: &'a [Held]) -> Vec<BTreeSet<Request<'a>>> {
    let mut graph = vec![BTreeSet::new(); cfg.lock_count()];
    for (id, node) in cfg.nodes().iter().enumerate() {
        if let Node::Acquire { lock, .. } = node {
            // Record the request even if this acquire could block forever.
            for (source, required) in states[id].requirements() {
                graph[source.0].insert(Request {
                    target: *lock,
                    thread: cfg.thread_of(id),
                    required,
                });
            }
        }
    }
    graph
}

// Kosaraju's algorithm keeps the thread-constrained search inside strongly
// connected components. This avoids enumerating paths through acyclic code.
fn components(graph: &LockGraph) -> Vec<Option<LockId>> {
    let mut reverse = vec![Vec::new(); graph.len()];
    let mut seen = vec![false; graph.len()];
    let mut finished = Vec::new();
    for root in (0..graph.len()).map(LockId) {
        if seen[root.0] {
            continue;
        }
        seen[root.0] = true;
        let mut path = vec![(root, graph[root.0].iter())];
        while let Some((lock, edges)) = path.last_mut() {
            let Some(&next) = edges.next() else {
                finished.push(*lock);
                path.pop();
                continue;
            };
            reverse[next.0].push(*lock);
            if !seen[next.0] {
                seen[next.0] = true;
                path.push((next, graph[next.0].iter()));
            }
        }
    }

    let mut component = vec![None; graph.len()];
    for root in finished.into_iter().rev() {
        if component[root.0].is_some() {
            continue;
        }
        component[root.0] = Some(root);
        let mut stack = vec![root];
        while let Some(lock) = stack.pop() {
            for &prev in &reverse[lock.0] {
                if component[prev.0].is_none() {
                    component[prev.0] = Some(root);
                    stack.push(prev);
                }
            }
        }
    }
    component
}

fn find_cycle(graph: &LockGraph, requests: &[BTreeSet<Request>]) -> Option<Vec<LockId>> {
    let component = components(graph);
    let mut on_path = vec![false; graph.len()];
    let mut waiting = BTreeSet::new();
    let mut occupied = LockSet::new();
    for root in (0..graph.len()).map(LockId) {
        // Each frame reserves its incoming thread and required locks until
        // backtracking. These sets are disjoint, so removal needs no counts.
        let mut path = vec![(root, None::<&Request>, requests[root.0].iter())];
        on_path[root.0] = true;
        while let Some((lock, incoming, edges)) = path.last_mut() {
            let Some(request) = edges.next() else {
                on_path[lock.0] = false;
                if let Some(previous) = incoming {
                    waiting.remove(&previous.thread);
                    for held in previous.required {
                        occupied.remove(held);
                    }
                }
                path.pop();
                continue;
            };
            // Search each simple cycle from its smallest lock ID only.
            let next = request.target;
            if next < root || component[next.0] != component[root.0] {
                continue;
            }
            if waiting.contains(&request.thread) || !occupied.is_disjoint(request.required) {
                continue;
            }
            if next == root {
                let mut cycle: Vec<_> = path.iter().map(|&(id, _, _)| id).collect();
                cycle.push(root);
                return Some(cycle);
            }
            if !on_path[next.0] {
                on_path[next.0] = true;
                waiting.insert(request.thread);
                occupied.extend(request.required);
                path.push((next, Some(request), requests[next.0].iter()));
            }
        }
    }
    None
}
