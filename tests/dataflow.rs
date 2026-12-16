use deadlock_analysis::{
    analysis::{Analysis, LockSet, analyze},
    ast::LockId,
    cfg::{Cfg, Node},
    parser::parse,
};

fn run(source: &str) -> (Cfg, Analysis) {
    let cfg = Cfg::build(&parse(source).unwrap());
    let result = analyze(&cfg);
    (cfg, result)
}

const A: LockId = LockId(0);
const B: LockId = LockId(1);
const C: LockId = LockId(2);

#[test]
fn optional_acquire_generates_an_edge_at_the_later_request() {
    let (cfg, r) = run("main { if * { acquire(A) } acquire(B) }");
    for (id, node) in cfg.nodes().iter().enumerate() {
        if let Node::Acquire { lock, .. } = node {
            let expected = if *lock == A {
                LockSet::new()
            } else {
                LockSet::from([A])
            };
            assert_eq!(r.held_before[id], expected);
        }
    }
    assert_eq!(r.lock_graph, [LockSet::from([B]), LockSet::new()]);
    assert!(r.cycle.is_none());
}

#[test]
fn release_on_one_arm_preserves_facts_from_the_other() {
    let (cfg, r) = run("main { acquire(A) if * { release(A) acquire(B) } acquire(C) }");
    let request_c = cfg
        .nodes()
        .iter()
        .position(|n| matches!(n, Node::Acquire { lock: C, .. }))
        .unwrap();
    assert_eq!(r.held_before[request_c], LockSet::from([A, B]));
    assert_eq!(
        r.lock_graph,
        [LockSet::from([C]), LockSet::from([C]), LockSet::new()]
    );
    assert!(r.cycle.is_none());
}

#[test]
fn releasing_on_both_arms_kills_the_fact() {
    let (_, r) = run("main { acquire(A) if * { release(A) } else { release(A) } acquire(B) }");
    assert!(r.lock_graph.iter().all(LockSet::is_empty));
}

#[test]
fn held_sets_stay_in_their_own_thread_at_nested_forks() {
    let (_, r) =
        run("main { acquire(A) fork { acquire(B) fork { acquire(C) } acquire(D) } acquire(E) }");
    assert_eq!(r.lock_graph[A.0], LockSet::from([LockId(4)]));
    assert_eq!(r.lock_graph[B.0], LockSet::from([LockId(3)]));
    assert!(r.lock_graph[2..].iter().all(LockSet::is_empty));
    assert!(r.cycle.is_none());
}

#[test]
fn circular_wait_in_children_is_reported_while_main_can_still_run() {
    let (_, r) =
        run("main { fork { acquire(A) acquire(B) } fork { acquire(B) acquire(A) } acquire(C) }");
    assert_eq!(r.cycle, Some(vec![A, B, A]));
}

#[test]
fn three_threads_can_form_a_cycle() {
    let (_, r) = run(
        "main { fork { acquire(A) acquire(B) } fork { acquire(B) acquire(C) } acquire(C) acquire(A) }",
    );
    assert_eq!(r.cycle, Some(vec![A, B, C, A]));
}

#[test]
fn a_blocking_self_request_generates_a_self_loop() {
    let (_, r) = run("main { acquire(A) acquire(A) }");
    assert_eq!(r.cycle, Some(vec![A, A]));
}

#[test]
fn sequential_reverse_order_in_one_thread_is_not_a_deadlock() {
    let (_, r) = run("main { acquire(A) acquire(B) release(B) release(A) acquire(B) acquire(A) }");
    assert_eq!(r.lock_graph, [LockSet::from([B]), LockSet::from([A])]);
    assert!(r.cycle.is_none());
}

#[test]
fn opposite_branches_in_one_thread_cannot_wait_for_each_other() {
    let (_, r) = run("main {
        if * { acquire(A) acquire(B) } else { acquire(B) acquire(A) }
    }");
    assert!(r.cycle.is_none());
}

#[test]
fn a_cycle_needs_a_distinct_thread_for_every_edge() {
    // Three threads occur in the cycle, but only main can supply A->B and C->A.
    let (_, r) = run("main {
        acquire(A) acquire(B) release(B) release(A)
        fork { acquire(B) acquire(C) }
        fork { acquire(B) acquire(C) }
        acquire(C) acquire(A)
    }");
    assert!(r.cycle.is_none());
}

#[test]
fn a_shared_edge_can_use_the_child_when_main_is_needed_for_the_reverse_edge() {
    let (cfg, r) = run("main {
        fork { acquire(A) acquire(B) }
        acquire(A) acquire(B) release(B) release(A)
        acquire(B) acquire(A)
    }");
    let Node::Fork { child_entry, .. } = cfg.nodes()[cfg.entry()] else {
        panic!("expected fork")
    };
    let parent = cfg.thread_of(cfg.entry());
    let child = cfg.thread_of(child_entry);
    assert_ne!(parent, child);
    assert_eq!(r.thread_edges[A.0], [(B, parent), (B, child)].into());
    assert_eq!(r.thread_edges[B.0], [(A, parent)].into());
    assert_eq!(r.cycle, Some(vec![A, B, A]));
}

#[test]
fn rejecting_a_short_cycle_does_not_hide_a_longer_one() {
    let (_, r) = run("main {
        fork { acquire(A) acquire(B) release(B) release(A) acquire(B) acquire(A) }
        fork { acquire(B) acquire(C) }
        acquire(C) acquire(A)
    }");
    assert_eq!(r.cycle, Some(vec![A, B, C, A]));
}

#[test]
fn a_nested_fork_can_deadlock_with_its_parent() {
    let (_, r) = run("main { fork {
        fork { acquire(A) acquire(B) }
        acquire(B) acquire(A)
    } }");
    assert_eq!(r.cycle, Some(vec![A, B, A]));
}

#[test]
fn empty_program_and_empty_blocks_have_no_cycle() {
    for source in ["main {}", "main { if * {} else {} fork {} }"] {
        let (_, r) = run(source);
        assert!(r.lock_graph.is_empty());
        assert!(r.cycle.is_none());
    }
}

#[test]
fn witness_excludes_the_path_leading_into_a_cycle() {
    let (_, r) =
        run("main { acquire(A) acquire(B) release(A) fork { acquire(C) acquire(B) } acquire(C) }");
    assert_eq!(r.cycle, Some(vec![B, C, B]));
}
