use crate::ast::{Block, LockId, Program, Stmt};

pub type NodeId = usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Node {
    Exit,
    Acquire {
        lock: LockId,
        next: NodeId,
    },
    Release {
        lock: LockId,
        next: NodeId,
    },
    Choice {
        then_entry: NodeId,
        else_entry: NodeId,
    },
    Fork {
        parent_next: NodeId,
        child_entry: NodeId,
    },
}

#[derive(Debug)]
pub struct Cfg {
    nodes: Vec<Node>,
    entry: NodeId,
    lock_count: usize,
}

impl Cfg {
    pub fn build(program: &Program) -> Self {
        let mut cfg = Self {
            nodes: Vec::new(),
            entry: 0,
            lock_count: program.locks.len(),
        };
        let main_exit = cfg.push(Node::Exit);
        cfg.entry = cfg.block(&program.main, main_exit);
        cfg
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }
    pub fn entry(&self) -> NodeId {
        self.entry
    }
    pub fn lock_count(&self) -> usize {
        self.lock_count
    }

    /// Emit each successor before its predecessors, so descending IDs form a
    /// topological order. An empty block starts at its continuation.
    fn block(&mut self, statements: &Block, mut next: NodeId) -> NodeId {
        for stmt in statements.iter().rev() {
            let node = match stmt {
                Stmt::Acquire(lock) => Node::Acquire { lock: *lock, next },
                Stmt::Release(lock) => Node::Release { lock: *lock, next },
                Stmt::If {
                    then_block,
                    else_block,
                } => Node::Choice {
                    then_entry: self.block(then_block, next),
                    else_entry: self.block(else_block, next),
                },
                Stmt::Fork(body) => {
                    let child_exit = self.push(Node::Exit);
                    Node::Fork {
                        parent_next: next,
                        child_entry: self.block(body, child_exit),
                    }
                }
            };
            next = self.push(node);
        }
        next
    }

    fn push(&mut self, node: Node) -> NodeId {
        let id = self.nodes.len();
        self.nodes.push(node);
        id
    }
}
