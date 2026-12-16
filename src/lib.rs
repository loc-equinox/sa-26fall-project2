//! Checks reachable circular lock waits in a loop-free fork language. Locks
//! are global, initially free, exclusive and non-reentrant. Only the owner
//! releases a lock. Each `if *` independently permits either branch.
//!
//! At every acquire, the requesting thread's actual locks are contained in
//! its may-held input: entry is empty, fork preserves only the parent's
//! holdings, and branch joins take unions. Thus every concrete circular
//! wait contributes a cycle of lock-order edges. Edges from incompatible
//! schedules or different times can also combine into a reported cycle.

pub mod analysis;
pub mod ast;
pub mod cfg;
pub mod parser;
