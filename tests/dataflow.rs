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
fn single_thread_reversing_lock_order_is_an_allowed_false_positive() {
    let (_, r) = run("main { acquire(A) acquire(B) release(B) release(A) acquire(B) acquire(A) }");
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
    let (_, r) = run("main { acquire(A) acquire(B) release(A) acquire(C) release(B) acquire(B) }");
    assert_eq!(r.cycle, Some(vec![B, C, B]));
}
