//! photocore — local, offline photo understanding for the Photo Organizer app.
//!
//! * `clip`    : zero-shot auto-categorisation (CLIP / SigLIP2 image encoder)
//! * `face`    : face detection + identity embeddings (InsightFace buffalo models)
//! * `cluster` : grouping faces into people
//! * `search`  : text search over stored image embeddings
//!
//! Everything runs on CPU by default; GPU execution providers are opt-in features.

pub mod clip;
pub mod cluster;
pub mod face;
pub mod imageio;
pub mod registry;
pub mod runtime;
pub mod vecmath;
pub mod db;
pub mod export;
pub mod indexer;
pub mod models;
pub mod people;
pub mod queries;
pub mod search;
