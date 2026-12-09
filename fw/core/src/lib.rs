//! Hardware-independent Sedno logic: the Meritum protocol engine, disk image
//! handling and API types. Everything here is tested on the PC.

pub mod api;
pub mod button;
pub mod charset;
pub mod drives;
pub mod fdc;
pub mod img;
pub mod img_dsk;
pub mod img_raw;
pub mod metadata;
pub mod queue;
pub mod update;
