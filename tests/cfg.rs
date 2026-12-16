use deadlock_analysis::{
    ast::LockId,
    cfg::{Cfg, Node},
    parser::parse,
};

#[test]
fn choice_arms_reach_the_same_continuation() {
    let p = parse("main { if * { acquire(A) } else { acquire(B) } release(A) }").unwrap();
    let cfg = Cfg::build(&p);
    let nodes = cfg.nodes();
    let Node::Choice {
        then_entry,
        else_entry,
    } = nodes[cfg.entry()]
    else {
        panic!("expected choice")
    };
    let Node::Acquire {
        lock: LockId(0),
        next,
    } = nodes[then_entry]
    else {
        panic!("expected A")
    };
    assert_eq!(
        nodes[else_entry],
        Node::Acquire {
            lock: LockId(1),
            next
        }
    );
    let Node::Release {
        lock: LockId(0),
        next: exit,
    } = nodes[next]
    else {
        panic!("expected release")
    };
    assert_eq!(nodes[exit], Node::Exit);
}

#[test]
fn omitted_else_skips_the_then_arm() {
    let p = parse("main { if * { acquire(A) } acquire(B) }").unwrap();
    let cfg = Cfg::build(&p);
    let nodes = cfg.nodes();
    let Node::Choice {
        then_entry,
        else_entry,
    } = nodes[cfg.entry()]
    else {
        panic!("expected choice")
    };
    assert_eq!(
        nodes[then_entry],
        Node::Acquire {
            lock: LockId(0),
            next: else_entry
        }
    );
    assert!(matches!(
        nodes[else_entry],
        Node::Acquire {
            lock: LockId(1),
            ..
        }
    ));
}

#[test]
fn nested_forks_have_separate_thread_exits() {
    let p = parse("main { fork { fork {} acquire(A) } release(B) }").unwrap();
    let cfg = Cfg::build(&p);
    let nodes = cfg.nodes();
    let Node::Fork {
        parent_next,
        child_entry,
    } = nodes[cfg.entry()]
    else {
        panic!("expected fork")
    };
    let Node::Fork {
        parent_next: child_next,
        child_entry: grandchild_exit,
    } = nodes[child_entry]
    else {
        panic!("expected inner fork")
    };
    let Node::Release {
        lock: LockId(1),
        next: main_exit,
    } = nodes[parent_next]
    else {
        panic!("expected release")
    };
    let Node::Acquire {
        lock: LockId(0),
        next: child_exit,
    } = nodes[child_next]
    else {
        panic!("expected acquire")
    };
    for exit in [main_exit, child_exit, grandchild_exit] {
        assert_eq!(nodes[exit], Node::Exit);
    }
    assert_ne!(main_exit, child_exit);
    assert_ne!(main_exit, grandchild_exit);
    assert_ne!(child_exit, grandchild_exit);
}

#[test]
fn all_edges_respect_reverse_allocation_order() {
    let p = parse("main { fork { if * {} else { fork {} } } if * { release(A) } }").unwrap();
    let cfg = Cfg::build(&p);
    let mut reachable = vec![false; cfg.nodes().len()];
    reachable[cfg.entry()] = true;
    for (id, &node) in cfg.nodes().iter().enumerate().rev() {
        assert!(reachable[id]);
        let successors = match node {
            Node::Exit => vec![],
            Node::Acquire { next, .. } | Node::Release { next, .. } => vec![next],
            Node::Choice {
                then_entry,
                else_entry,
            } => vec![then_entry, else_entry],
            Node::Fork {
                parent_next,
                child_entry,
            } => vec![parent_next, child_entry],
        };
        for succ in successors {
            assert!(id > succ);
            reachable[succ] = true;
        }
    }
}

#[test]
fn syntax_errors_have_a_location() {
    for (source, position) in [
        ("main {\n if p {}", "2:5"),
        ("main { acquire(1A) }", "1:16"),
        ("main { fork {}", "1:15"),
        ("main {} main {}", "1:9"),
        ("main { 🔒 }", "1:8"),
    ] {
        assert!(parse(source).unwrap_err().starts_with(position), "{source}");
    }
}
