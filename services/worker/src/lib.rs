//! EduTracer background worker: drains the transactional outbox (`outbox_jobs`).
//!
//! Producers (services/api and apps/admin) insert rows in the same transaction
//! as their data change. Workers claim due rows with `FOR UPDATE SKIP LOCKED`,
//! so any number of worker instances can run side by side without double work.

pub mod maintenance;
pub mod outbox;
pub mod pdf;
pub mod push;
pub mod reminders;
pub mod report_card;
pub mod storage;
