//! Object storage for attachments (design §5.6): presigning lives in the
//! shared `objstore` crate (also used by the worker); re-exported here so
//! API code keeps using `crate::storage`.

pub use objstore::*;
