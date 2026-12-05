/*
 * SPDX-License-Identifier: MPL-2.0
 *
 * Copyright (c) 2026 Yu-yu0202
 *
 * This Source Code Form is subject to the terms of the
 * Mozilla Public License, v. 2.0. If a copy of the MPL
 * was not distributed with this file, You can obtain one at
 * https://mozilla.org/MPL/2.0/.
 */

//! Source registration and lookup tests.

use camino::Utf8Path;
use rustable_environment::source::{
    FileId, SourceFile, SourceRoot, SourceRootId, SourceStore, SourceStoreError,
};

fn file(path: &str) -> SourceFile {
    SourceFile {
        path: path.into(),
        content: "pub struct Point;".into(),
    }
}

#[test]
fn registers_files_and_roots_in_order() -> Result<(), SourceStoreError> {
    let mut store = SourceStore::new();
    let first = store.insert_file(file("/my_lib/src/lib.rs"))?;
    let second = store.insert_file(file("/my_lib/src/座標.rs"))?;
    let root = store.insert_root(SourceRoot {
        files: vec![first, second],
    })?;

    assert_eq!(first, FileId(0));
    assert_eq!(second, FileId(1));
    assert_eq!(root, SourceRootId(0));
    assert_eq!(
        store.file_id(Utf8Path::new("/my_lib/src/座標.rs")),
        Some(second)
    );
    assert_eq!(
        store.file(first).map(|file| file.content.as_ref()),
        Some("pub struct Point;")
    );
    assert_eq!(
        store.root(root).map(|root| root.files.as_slice()),
        Some([first, second].as_slice())
    );
    assert_eq!(store.root_for_file(second), Some(root));
    assert_eq!(
        store.files().map(|(id, _)| id).collect::<Vec<_>>(),
        [first, second]
    );
    assert_eq!(store.roots().map(|(id, _)| id).collect::<Vec<_>>(), [root]);
    assert!(store.file(FileId(2)).is_none());
    assert!(store.root(SourceRootId(1)).is_none());
    Ok(())
}

#[test]
fn invalid_registrations_leave_store_unchanged() -> Result<(), SourceStoreError> {
    let mut store = SourceStore::new();
    let first = store.insert_file(file("/a.rs"))?;
    assert_eq!(
        store.insert_file(SourceFile {
            path: "/a.rs".into(),
            content: "changed".into(),
        }),
        Err(SourceStoreError::DuplicatePath("/a.rs".into()))
    );
    let second = store.insert_file(file("/b.rs"))?;
    assert_eq!(second, FileId(1));
    assert_eq!(store.file_id(Utf8Path::new("/a.rs")), Some(first));
    assert_eq!(
        store.file(first).map(|file| file.content.as_ref()),
        Some("pub struct Point;")
    );

    let unknown = FileId(42);
    assert_eq!(
        store.insert_root(SourceRoot {
            files: vec![first, unknown],
        }),
        Err(SourceStoreError::UnknownFile(unknown))
    );
    assert_eq!(
        store.insert_root(SourceRoot {
            files: vec![first, second, first],
        }),
        Err(SourceStoreError::DuplicateFile(first))
    );
    assert_eq!(store.roots().len(), 0);
    assert_eq!(store.root_for_file(first), None);
    assert_eq!(store.root_for_file(second), None);

    let root = store.insert_root(SourceRoot { files: vec![first] })?;
    assert_eq!(
        store.insert_root(SourceRoot {
            files: vec![second, first],
        }),
        Err(SourceStoreError::FileAlreadyInRoot { file: first, root })
    );
    assert_eq!(store.roots().len(), 1);
    assert_eq!(store.root_for_file(first), Some(root));
    assert_eq!(store.root_for_file(second), None);
    assert_eq!(
        store.insert_root(SourceRoot {
            files: vec![second]
        })?,
        SourceRootId(1)
    );
    Ok(())
}

#[test]
fn rejects_noncanonical_virtual_file_paths() -> Result<(), SourceStoreError> {
    let mut store = SourceStore::new();
    let id = store.insert_file(file("/src/lib.rs"))?;
    for path in [
        "",
        "/",
        "src/lib.rs",
        "C:/src/lib.rs",
        "//src/lib.rs",
        "/src//lib.rs",
        "/src/lib.rs/",
        "/src/./lib.rs",
        "/src/../lib.rs",
        "/src\\lib.rs",
        "/src/\0.rs",
    ] {
        assert_eq!(
            store.insert_file(file(path)),
            Err(SourceStoreError::InvalidPath(path.into()))
        );
        assert_eq!(store.file_id(Utf8Path::new(path)), None);
    }
    assert_eq!(store.files().len(), 1);
    assert_eq!(store.file_id(Utf8Path::new("/src/lib.rs")), Some(id));
    Ok(())
}
