use deadlock_analysis::{
    analysis::{Analysis, analyze},
    ast::LockId,
    cfg::Cfg,
    parser::parse,
};

fn run(program: &str) -> Analysis {
    analyze(&Cfg::build(&parse(program).unwrap()))
}

// In these programs the locks first appear in the order G, A, B, ...
const A: LockId = LockId(1);
const B: LockId = LockId(2);

#[test]
fn common_guard_rules_out_the_wait_but_preserves_both_order_edges() {
    let result = run("main {
        fork { acquire(G) acquire(A) acquire(B) release(B) release(A) release(G) }
        fork { acquire(G) acquire(B) acquire(A) release(A) release(B) release(G) }
    }");
    assert!(result.lock_graph[A.0].contains(&B));
    assert!(result.lock_graph[B.0].contains(&A));
    assert!(result.cycle.is_none());
}

#[test]
fn a_guard_on_only_some_paths_must_not_suppress_a_real_wait() {
    let result = run("main {
        fork { acquire(G) acquire(A) acquire(B) }
        if * { acquire(G) }
        acquire(B) acquire(A)
    }");
    assert_eq!(result.cycle, Some(vec![A, B, A]));
}

#[test]
fn only_paths_holding_the_source_lock_contribute_to_an_edge() {
    let result = run("main {
        fork { acquire(G) acquire(A) acquire(B) }
        if * { acquire(G) acquire(B) }
        acquire(A)
    }");
    // Reaching acquire(A) without G is possible, but then B is absent too.
    assert!(result.lock_graph[B.0].contains(&A));
    assert!(result.cycle.is_none());
}

#[test]
fn guards_are_intersected_when_both_branches_can_supply_the_edge() {
    let result = run("main {
        fork { acquire(G) acquire(A) acquire(B) }
        if * { acquire(G) acquire(B) } else { if * { acquire(B) } }
        acquire(A)
    }");
    // B is optional, and holding it on the inner branch does not require G.
    assert_eq!(result.cycle, Some(vec![A, B, A]));
}

#[test]
fn releasing_the_guard_before_the_request_permits_a_deadlock() {
    let result = run("main {
        fork { acquire(G) acquire(A) release(G) acquire(B) }
        acquire(G) acquire(B) acquire(A)
    }");
    assert_eq!(result.cycle, Some(vec![A, B, A]));
}

#[test]
fn different_sites_in_one_thread_can_supply_the_same_edge() {
    let result = run("main {
        fork { acquire(G) acquire(A) acquire(B) }
        if * { acquire(G) acquire(B) acquire(A) }
        else { acquire(B) acquire(A) }
    }");
    assert_eq!(result.cycle, Some(vec![A, B, A]));
}

#[test]
fn even_nonadjacent_waiters_cannot_hold_the_same_guard() {
    let result = run("main {
        fork { acquire(G) acquire(A) acquire(B) }
        fork { acquire(B) acquire(C) }
        fork { acquire(G) acquire(C) acquire(D) }
        acquire(D) acquire(A)
    }");
    assert!(result.cycle.is_none());
}

#[test]
fn guarded_cycle_does_not_hide_another_cycle_sharing_an_edge() {
    let result = run("main {
        fork { acquire(G) acquire(A) acquire(B) }
        fork { acquire(G) acquire(B) acquire(A) }
        fork { acquire(B) acquire(C) }
        acquire(C) acquire(A)
    }");
    assert_eq!(result.cycle, Some(vec![A, B, LockId(3), A]));
}
