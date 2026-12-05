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

//! Tests [`Analyzer::completions`] works as expected.

use rustable_analyzer::analyzer::Analyzer;

const SOURCE: &str = r#"
struct Point {
    x: i64,
    y: i64,
}

impl Point {
    fn norm(&self) -> i64 {
        self.x * self.x + self.y * self.y
    }
}

fn main() {
    let p = Point { x: 1, y: 2 };
    p.
}
"#;

#[test]
fn struct_field_completion() {
    let mut analyzer = Analyzer::new();

    let offset = SOURCE.rfind("p.").unwrap() + 2;

    analyzer.set_source(SOURCE.to_owned());

    let items = analyzer.completions(offset as u32).unwrap();

    println!("{items:#?}");

    assert!(items.iter().any(|i| i.label == "x"));
    assert!(items.iter().any(|i| i.label == "y"));
    assert!(items.iter().any(|i| i.label.starts_with("norm")));
}
