use std::collections::BTreeSet;

use crate::ast::LockId;
use crate::cfg::{Cfg, Node, ThreadId};

pub type LockSet = BTreeSet<LockId>;
/// Indexed by held lock. Each successor is a lock requested while holding it.
pub type LockGraph = Vec<LockSet>;

/// Indexed by held lock. A request can have several possible waiting threads.
pub type ThreadEdges = Vec<BTreeSet<(LockId, ThreadId)>>;

pub struct Analysis {
    pub held_before: Vec<LockSet>,
    pub lock_graph: LockGraph,
    pub thread_edges: ThreadEdges,
    /// Every edge can be assigned a distinct waiting thread. The first lock
    /// is repeated at the end of the witness.
    pub cycle: Option<Vec<LockId>>,
}

pub fn analyze(cfg: &Cfg) -> Analysis {
    let held_before = compute_held_sets(cfg);
    let thread_edges = build_lock_graph(cfg, &held_before);
    let lock_graph = thread_edges
        .iter()
        .map(|edges| edges.iter().map(|&(lock, _)| lock).collect())
        .collect();
    let cycle = find_cycle(&lock_graph, &thread_edges);
    Analysis {
        held_before,
        lock_graph,
        thread_edges,
        cycle,
    }
}

fn compute_held_sets(cfg: &Cfg) -> Vec<LockSet> {
    let mut inputs = vec![LockSet::new(); cfg.nodes().len()];
    for (id, &node) in cfg.nodes().iter().enumerate().rev() {
        // All predecessors have contributed to IN[id]. Only successors
        // (lower IDs) are mutated, so IN remains available for edge collection.
        let (successors, current) = inputs.split_at_mut(id);
        let held = &current[0];
        match node {
            Node::Exit => {}
            Node::Acquire { lock, next } => {
                successors[next].extend(held);
                successors[next].insert(lock);
            }
            Node::Release { lock, next } => {
                successors[next].extend(held.iter().copied().filter(|&other| other != lock));
            }
            Node::Choice {
                then_entry,
                else_entry,
            } => {
                successors[then_entry].extend(held);
                successors[else_entry].extend(held);
            }
            Node::Fork { parent_next, .. } => {
                successors[parent_next].extend(held);
                // The child starts with an empty set. Its nodes still run in
                // this traversal, including when the parent immediately exits.
            }
        }
    }
    inputs
}

fn build_lock_graph(cfg: &Cfg, held_before: &[LockSet]) -> ThreadEdges {
    let mut graph = vec![BTreeSet::new(); cfg.lock_count()];
    for (id, node) in cfg.nodes().iter().enumerate() {
        if let Node::Acquire { lock, .. } = node {
            // Record the request even if this acquire could block forever.
            for owner_lock in &held_before[id] {
                graph[owner_lock.0].insert((*lock, cfg.thread_of(id)));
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

fn find_cycle(graph: &LockGraph, requests: &ThreadEdges) -> Option<Vec<LockId>> {
    let component = components(graph);
    let mut on_path = vec![false; graph.len()];
    let mut waiting = BTreeSet::new();
    for root in (0..graph.len()).map(LockId) {
        // Each frame owns its incoming edge's thread until we backtrack.
        // Another path to this lock may have different threads available.
        let mut path = vec![(root, None, requests[root.0].iter())];
        on_path[root.0] = true;
        while let Some((lock, incoming, edges)) = path.last_mut() {
            let Some(&(next, thread)) = edges.next() else {
                on_path[lock.0] = false;
                if let Some(t) = incoming {
                    waiting.remove(t);
                }
                path.pop();
                continue;
            };
            // Search each simple cycle from its smallest lock ID only.
            if next < root || component[next.0] != component[root.0] || waiting.contains(&thread) {
                continue;
            }
            if next == root {
                let mut cycle: Vec<_> = path.iter().map(|&(id, _, _)| id).collect();
                cycle.push(root);
                return Some(cycle);
            }
            if !on_path[next.0] {
                on_path[next.0] = true;
                waiting.insert(thread);
                path.push((next, Some(thread), requests[next.0].iter()));
            }
        }
    }
    None
}
