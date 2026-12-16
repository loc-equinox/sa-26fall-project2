use std::collections::BTreeSet;

use crate::ast::LockId;
use crate::cfg::{Cfg, Node};

pub type LockSet = BTreeSet<LockId>;
/// Indexed by held lock. Each successor is a lock requested while holding it.
pub type LockGraph = Vec<LockSet>;

pub struct Analysis {
    pub held_before: Vec<LockSet>,
    pub lock_graph: LockGraph,
    /// The first lock is repeated at the end of the witness.
    pub cycle: Option<Vec<LockId>>,
}

pub fn analyze(cfg: &Cfg) -> Analysis {
    let held_before = compute_held_sets(cfg);
    let lock_graph = build_lock_graph(cfg, &held_before);
    let cycle = find_cycle(&lock_graph);
    Analysis {
        held_before,
        lock_graph,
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

fn build_lock_graph(cfg: &Cfg, held_before: &[LockSet]) -> LockGraph {
    let mut graph = vec![LockSet::new(); cfg.lock_count()];
    for (node, held) in cfg.nodes().iter().zip(held_before) {
        if let Node::Acquire { lock, .. } = node {
            // Record the request even if this acquire could block forever.
            for owner_lock in held {
                graph[owner_lock.0].insert(*lock);
            }
        }
    }
    graph
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    New,
    OnPath,
    Done,
}

fn find_cycle(graph: &LockGraph) -> Option<Vec<LockId>> {
    let mut visits = vec![Visit::New; graph.len()];
    for root in (0..graph.len()).map(LockId) {
        if visits[root.0] != Visit::New {
            continue;
        }
        visits[root.0] = Visit::OnPath;
        let mut path = vec![(root, graph[root.0].iter())];
        while let Some((lock, edges)) = path.last_mut() {
            let Some(&next) = edges.next() else {
                visits[lock.0] = Visit::Done;
                path.pop();
                continue;
            };
            match visits[next.0] {
                Visit::Done => {}
                Visit::New => {
                    visits[next.0] = Visit::OnPath;
                    path.push((next, graph[next.0].iter()));
                }
                Visit::OnPath => {
                    let mut cycle: Vec<_> = path
                        .iter()
                        .map(|(id, _)| *id)
                        .skip_while(|&id| id != next)
                        .collect();
                    cycle.push(next);
                    return Some(cycle);
                }
            }
        }
    }
    None
}
