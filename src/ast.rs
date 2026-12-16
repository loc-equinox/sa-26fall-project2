#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LockId(pub usize);

#[derive(Debug)]
pub struct Program {
    pub main: Block,
    /// Indexed by LockId, shared across all blocks and threads.
    pub locks: Vec<String>,
}

pub type Block = Vec<Stmt>;

#[derive(Debug)]
pub enum Stmt {
    Acquire(LockId),
    Release(LockId),
    Fork(Block),
    If {
        then_block: Block,
        else_block: Block,
    },
}
