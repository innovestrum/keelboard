//! A board that has lost a file: no push can name one it doesn't have.

use keelboard::blobs::MemVolume;
use keelboard::{Store, Volume};

pub fn without_file(store: Store, url: &str) -> Store {
    let mut left = MemVolume::default();
    for meta in store.blobs().unwrap() {
        if meta.id.url() != url {
            let bytes = store.blob(meta.id).unwrap().unwrap().bytes;
            left.write(meta.id, &bytes).unwrap();
        }
    }
    store.with_volume(left).unwrap()
}
