use crate::ast::{Block, LockId, Program, Stmt};

pub type NodeId = usize;

/// Each thread has a unique exit node. In this loop-free language every
/// fork site creates at most one thread, so its child's exit is a stable ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ThreadId(NodeId);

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
    threads: Vec<ThreadId>,
    entry: NodeId,
    lock_count: usize,
}

impl Cfg {
    pub fn build(program: &Program) -> Self {
        let mut cfg = Self {
            nodes: Vec::new(),
            threads: Vec::new(),
            entry: 0,
            lock_count: program.locks.len(),
        };
        cfg.entry = cfg.thread(&program.main);
        cfg
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }
    pub fn thread_of(&self, node: NodeId) -> ThreadId {
        self.threads[node]
    }
    pub fn entry(&self) -> NodeId {
        self.entry
    }
    pub fn lock_count(&self) -> usize {
        self.lock_count
    }

    fn thread(&mut self, body: &Block) -> NodeId {
        let thread = ThreadId(self.nodes.len());
        let exit = self.push(Node::Exit, thread);
        self.block(body, exit)
    }

    /// Emit each successor before its predecessors, so descending IDs form a
    /// topological order. An empty block starts at its continuation.
    fn block(&mut self, statements: &Block, mut next: NodeId) -> NodeId {
        let thread = self.thread_of(next);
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
                Stmt::Fork(body) => Node::Fork {
                    parent_next: next,
                    child_entry: self.thread(body),
                },
            };
            next = self.push(node, thread);
        }
        next
    }

    fn push(&mut self, node: Node, thread: ThreadId) -> NodeId {
        let id = self.nodes.len();
        self.nodes.push(node);
        self.threads.push(thread);
        id
    }
}
