//! The keys of a test board, and a browser signed in with them.

#![allow(dead_code)] // compiled into each test file that names it, and none of them needs all of it

use std::path::{Path, PathBuf};

use keelboard::{Access, Secret};

pub struct Owner {
    pub data_dir: PathBuf,
    pub key: Secret,
    pub sign_in: String,
}

impl Owner {
    /// Replaces whatever keys `data_dir` had.
    pub fn of(data_dir: &Path) -> Self {
        std::fs::create_dir_all(data_dir).unwrap();
        let mut access = Access::open(data_dir).unwrap();
        let key = access.new_owner_key().unwrap();
        let sign_in = access.sign_in(key.reveal()).unwrap().unwrap();
        Owner {
            data_dir: data_dir.to_owned(),
            key,
            sign_in: sign_in.reveal().to_owned(),
        }
    }

    pub fn header(&self) -> String {
        bearer(&self.sign_in)
    }
}

pub fn bearer(key: &str) -> String {
    format!("Authorization: Bearer {key}")
}
