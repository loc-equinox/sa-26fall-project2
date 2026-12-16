use deadlock_analysis::{analysis::analyze, cfg::Cfg, parser::parse};

#[derive(Clone, Copy)]
enum Op {
    Take(usize),
    Release(usize),
}

type Body = [Op; 4];

fn source(body: &Body) -> String {
    body.iter()
        .map(|op| match op {
            Op::Take(k) => format!("acquire(L{k})"),
            Op::Release(k) => format!("release(L{k})"),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// Concrete small-step execution for these two straight-line threads. Each
// recursive call executes exactly one enabled instruction of the chosen thread.
fn can_deadlock(threads: &[Body; 2], pc: [usize; 2], owners: [Option<usize>; 3]) -> bool {
    let mut waits_for = [None; 2];
    for thread in 0..2 {
        let Some(op) = threads[thread].get(pc[thread]) else {
            continue;
        };
        let mut next_owners = owners;
        match *op {
            Op::Take(k) => {
                if let Some(owner) = owners[k] {
                    waits_for[thread] = Some(owner);
                    continue;
                }
                next_owners[k] = Some(thread);
            }
            Op::Release(k) => {
                assert_eq!(owners[k], Some(thread));
                next_owners[k] = None;
            }
        }
        let mut next_pc = pc;
        next_pc[thread] += 1;
        if can_deadlock(threads, next_pc, next_owners) {
            return true;
        }
    }
    waits_for[0] == Some(0) || waits_for[1] == Some(1) || waits_for == [Some(1), Some(0)]
}

#[test]
fn every_concrete_cycle_in_the_two_thread_family_is_reported() {
    use Op::{Release, Take};
    let mut bodies = Vec::new();
    for a in 0..3 {
        for b in 0..3 {
            bodies.push([Take(a), Take(b), Release(b), Release(a)]);
            bodies.push([Take(a), Release(a), Take(b), Release(b)]);
        }
    }
    let mut concrete_positives = 0;
    for parent in &bodies {
        for child in &bodies {
            let program = format!("main {{ fork {{ {} }} {} }}", source(child), source(parent));
            let cfg = Cfg::build(&parse(&program).unwrap());
            let cycle = analyze(&cfg).cycle;
            if can_deadlock(&[*parent, *child], [0; 2], [None; 3]) {
                concrete_positives += 1;
                assert!(cycle.is_some(), "missed a concrete wait cycle in {program}");
            }
        }
    }
    // 99 pairs admit a self-deadlock, and 6 further pairs have opposite
    // nested acquisitions of two distinct locks.
    assert_eq!(concrete_positives, 105);
}
