//! Checks reachable circular lock waits in a loop-free fork language. Locks
//! are global, initially free, exclusive and non-reentrant. Only the owner
//! releases a lock. Each `if *` independently permits either branch.
//!
//! At every acquire, the requesting thread's actual locks are contained in
//! its may-held input: entry is empty, fork preserves only the parent's
//! holdings, and branch joins take unions. For an edge A -> B we intersect
//! the guarantees of the incoming paths on which the thread holds A at the
//! request for B. In a concrete cycle the waiting threads are distinct and
//! cannot own the same mutex. Requiring disjoint guaranteed lock sets therefore
//! preserves every real cycle, including self-deadlock. Compatible requests
//! may still come from mutually exclusive branches that spawn different threads.

pub mod analysis;
pub mod ast;
pub mod cfg;
pub mod parser;
