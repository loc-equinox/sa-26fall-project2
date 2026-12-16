//! Checks reachable circular lock waits in a loop-free fork language. Locks
//! are global, initially free, exclusive and non-reentrant. Only the owner
//! releases a lock. Each `if *` independently permits either branch.
//!
//! At every acquire, the requesting thread's actual locks are contained in
//! its may-held input: entry is empty, fork preserves only the parent's
//! holdings, and branch joins take unions. Each lock-order edge records
//! the requesting thread. In a concrete wait cycle each blocked thread
//! contributes one edge, so requiring distinct threads preserves all such
//! cycles, including self-deadlock. Different threads' requests can still
//! be mutually exclusive, for example when protected by a common lock.

pub mod analysis;
pub mod ast;
pub mod cfg;
pub mod parser;
